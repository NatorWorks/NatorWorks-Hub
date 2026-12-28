use crate::katalog::{self, Art, Asset, Merker, Programm, Release, System, HUB_ID};
use crate::netz::{self, Fehler};
use crate::system::{self, Auftrag, Installiert, SysFehler};
use crate::{symbol, vorschau, Abbruch};
use eframe::egui::{self, vec2, Align, Align2, Color32, ColorImage, Context, CornerRadius, FontFamily, FontId, Frame, Key, Layout, Margin, Pos2, Rect, RichText, Sense, Stroke, StrokeKind, TextureHandle, Ui, Vec2};
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};
use std::path::PathBuf;
use std::sync::mpsc::{channel, Receiver, Sender};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

const GRUND: Color32 = Color32::from_rgb(0x1d, 0x23, 0x26);
const SEITE: Color32 = Color32::from_rgb(0x16, 0x1b, 0x1e);
const KARTE: Color32 = Color32::from_rgb(0x28, 0x30, 0x34);
const RAND: Color32 = Color32::from_rgb(0x3b, 0x46, 0x4b);
const TEXT: Color32 = Color32::from_rgb(0xec, 0xef, 0xee);
const LEISE: Color32 = Color32::from_rgb(0xa9, 0xb4, 0xb6);
const GELB: Color32 = Color32::from_rgb(0xff, 0xc2, 0x33);
const DUNKEL: Color32 = Color32::from_rgb(0x1b, 0x21, 0x24);
const GRUEN: Color32 = Color32::from_rgb(0x7f, 0xcf, 0x9a);
const ROT: Color32 = Color32::from_rgb(0xff, 0x94, 0x80);

const SPENDE: &str = "https://www.paypal.me/saschapape";
const MAX_SHOTS: usize = 8;
const STUNDE: u64 = 3600;

#[derive(Serialize, Deserialize, Default)]
#[serde(default)]
struct Speicher {
    englisch: bool,
    merker: HashMap<String, Merker>,
    releases: HashMap<String, Option<Release>>,
    geprueft: u64,
    katalog: String,
}

/// Die Paketverwaltung verträgt immer nur einen Auftrag. Laden darf nebenher weiterlaufen.
static PAKETE: std::sync::Mutex<()> = std::sync::Mutex::new(());

#[derive(Clone)]
enum Lauf {
    Wartet,
    /// Deinstallation wartet, bis die laufende Installation fertig ist
    WartetWeg,
    Laedt(u64, u64),
    Installiert,
    Entfernt,
}
enum Meldung {
    Katalog(String),
    Release(String, Result<Option<Release>, Fehler>),
    GeprueftFertig,
    Bestand(HashMap<String, Installiert>),
    Lauf(String, Lauf),
    Fertig(String, Option<Merker>),
    Fehler(String, String),
    AuftragEnde,
    EntferntEnde,
    Vorschau(String, bool, ColorImage),
    Liste(String, bool, Vec<String>),
    Gross(String, bool, usize, Option<ColorImage>),
    Symbol(String, ColorImage),
}
#[derive(PartialEq, Clone, Copy)]
enum Ansicht {
    Alle,
    Installiert,
    Updates,
    Gruppe(&'static str),
}
enum Dialog {
    Entfernen(String),
    Neues(String),
    Ueber,
}
struct Gross {
    id: String,
    nr: usize,
    /// None: konnte nicht geladen werden
    bilder: HashMap<usize, Option<TextureHandle>>,
}
#[derive(PartialEq)]
enum Stand {
    Laedt,
    Fehlt,
    KeinPaket,
    Bereit,
    Update,
    Aktuell,
    NurInstalliert,
}

pub struct Hub {
    sys: System,
    distro: Vec<String>,
    s: Speicher,
    progs: Vec<Programm>,
    tx: Sender<Meldung>,
    rx: Receiver<Meldung>,
    ctx: Context,
    bestand: HashMap<String, Installiert>,
    prueft: bool,
    pruef_fehler: Option<Fehler>,
    laeufe: HashMap<String, Lauf>,
    fehler: HashMap<String, String>,
    schlange: Vec<String>,
    aktiv: bool,
    abbruch: HashMap<String, Abbruch>,
    auswahl: HashSet<String>,
    vorschau: HashMap<String, TextureHandle>,
    listen: HashMap<String, Vec<String>>,
    unterwegs: HashSet<(String, usize)>,
    symbole: HashMap<String, TextureHandle>,
    ansicht: Ansicht,
    dialog: Option<Dialog>,
    gross: Option<Gross>,
    hub_neu: bool,
}

fn jetzt() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0)
}
fn bild(b: &[u8], max: u32) -> Option<ColorImage> {
    let i = image::load_from_memory(b).ok()?;
    let i = if i.width() > max || i.height() > max { i.resize(max, max, image::imageops::FilterType::Triangle) } else { i };
    let r = i.to_rgba8();
    Some(ColorImage::from_rgba_unmultiplied([r.width() as usize, r.height() as usize], &r))
}
fn groesse(b: u64) -> String {
    let m = b as f64 / 1e6;
    if m >= 1000.0 {
        format!("{:.1} GB", m / 1000.0)
    } else if m >= 10.0 {
        format!("{m:.0} MB")
    } else {
        format!("{:.1} MB", m.max(0.1))
    }
}
fn fett(g: f32) -> FontId {
    FontId::new(g, FontFamily::Name("fett".into()))
}

impl Hub {
    pub fn neu(cc: &eframe::CreationContext) -> Self {
        stil(&cc.egui_ctx);
        let s: Speicher = std::fs::read(system::daten().join("stand.json")).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default();
        let (sys, distro) = system::erkennen();
        let (tx, rx) = channel();
        let mut h = Hub {
            sys,
            distro,
            progs: katalog::lesen(&s.katalog).unwrap_or_else(katalog::eingebaut),
            s,
            tx,
            rx,
            ctx: cc.egui_ctx.clone(),
            bestand: HashMap::new(),
            prueft: false,
            pruef_fehler: None,
            laeufe: HashMap::new(),
            fehler: HashMap::new(),
            schlange: vec![],
            aktiv: false,
            abbruch: HashMap::new(),
            auswahl: HashSet::new(),
            vorschau: HashMap::new(),
            listen: HashMap::new(),
            unterwegs: HashSet::new(),
            symbole: HashMap::new(),
            ansicht: Ansicht::Alle,
            dialog: None,
            gross: None,
            hub_neu: false,
        };
        // Reste abgebrochener Downloads
        let _ = std::fs::remove_dir_all(system::cache().join("downloads"));
        h.bestand_lesen();
        h.bilder_laden(false);
        // Häufiges Öffnen soll das Abfragelimit von GitHub nicht aufbrauchen.
        if jetzt().saturating_sub(h.s.geprueft) > STUNDE / 4 {
            h.pruefen();
        }
        h
    }

    fn t(&self, de: &'static str, en: &'static str) -> &'static str {
        if self.s.englisch { en } else { de }
    }
    fn speichern(&self) {
        let d = system::daten();
        let _ = std::fs::create_dir_all(&d);
        if let Ok(j) = serde_json::to_vec_pretty(&self.s) {
            if std::fs::write(d.join("stand.neu"), j).is_ok() {
                let _ = std::fs::rename(d.join("stand.neu"), d.join("stand.json"));
            }
        }
    }
    fn faden(&self, f: impl FnOnce(&(dyn Fn(Meldung) + Sync)) + Send + 'static) {
        let (tx, ctx) = (self.tx.clone(), self.ctx.clone());
        std::thread::spawn(move || {
            f(&|m| {
                let _ = tx.send(m);
                ctx.request_repaint();
            })
        });
    }
    fn bestand_lesen(&self) {
        let (p, m, s) = (self.progs.clone(), self.s.merker.clone(), self.sys);
        self.faden(move |s2| s2(Meldung::Bestand(system::installiert(&p, &m, s))));
    }

    /// Fragt bei GitHub Programmliste und neueste Versionen ab.
    fn pruefen(&mut self) {
        if self.prueft {
            return;
        }
        self.prueft = true;
        self.pruef_fehler = None;
        let mut progs = self.progs.clone();
        self.faden(move |send| {
            if let Ok(b) = netz::projektdatei(katalog::HUB_REPO, "programme.json", 1 << 20) {
                let t = String::from_utf8_lossy(&b).into_owned();
                if let Some(p) = katalog::lesen(&t) {
                    progs = p;
                    send(Meldung::Katalog(t));
                }
            }
            progs.insert(0, katalog::hub());
            for teil in progs.chunks(4) {
                let e: Vec<_> = std::thread::scope(|sc| {
                    let h: Vec<_> = teil.iter().map(|p| sc.spawn(move || (p.id.clone(), netz::release(&p.repo)))).collect();
                    h.into_iter().filter_map(|h| h.join().ok()).collect()
                });
                for (id, r) in e {
                    send(Meldung::Release(id, r));
                }
            }
            send(Meldung::GeprueftFertig);
        });
    }

    fn bildordner(id: &str, en: bool) -> PathBuf {
        system::cache().join("vorschau").join(if en { "en" } else { "de" }).join(id)
    }

    /// Kleine Vorschaubilder sind sofort da: aus dem Zwischenspeicher oder fest eingebaut. Danach holt jeder
    /// Faden nur die Bilderliste und das erste Bild. Alle weiteren Bilder kommen erst beim Anklicken.
    fn bilder_laden(&self, neu: bool) {
        let en = self.s.englisch;
        for p in self.progs.clone() {
            self.faden(move |send| {
                let o = Self::bildordner(&p.id, en);
                let klein = |b: &[u8]| bild(b, 640);
                let liste: Vec<String> = std::fs::read(o.join("liste.json")).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default();
                let alt = std::fs::read(o.join("klein")).ok();
                if let Some(b) = alt.as_deref().or(vorschau(&p.id, en)).and_then(klein) {
                    send(Meldung::Vorschau(p.id.clone(), en, b));
                }
                if let Some(b) = std::fs::read(o.join("icon")).ok().and_then(|b| bild(&b, 128)) {
                    send(Meldung::Symbol(p.id.clone(), b));
                }
                let da = !liste.is_empty();
                send(Meldung::Liste(p.id.clone(), en, liste));
                // Eine neue Hub-Version sieht einmal nach; ohne Bilder wird viel früher wieder nachgesehen.
                let marke = o.join("geprueft");
                let frist = Duration::from_secs(if da { 12 * STUNDE } else { STUNDE / 6 });
                let frisch = std::fs::read(&marke).is_ok_and(|v| v == env!("CARGO_PKG_VERSION").as_bytes()) && std::fs::metadata(&marke).and_then(|m| m.modified()).ok().and_then(|t| t.elapsed().ok()).is_some_and(|e| e < frist);
                if frisch && !neu {
                    return;
                }
                // Bei Netzfehlern bleibt alles, wie es ist.
                let Ok((liste, erstes)) = bilder_suchen(&p.repo, en) else { return };
                let _ = std::fs::remove_dir_all(o.join("gross"));
                let _ = std::fs::create_dir_all(o.join("gross"));
                send(Meldung::Liste(p.id.clone(), en, liste.clone()));
                if let Some(b) = erstes {
                    let _ = std::fs::write(o.join("gross").join(dateiname(&liste[0])), &b);
                    if let Some((kb, ci)) = verkleinern(&b) {
                        let _ = std::fs::write(o.join("klein"), kb);
                        send(Meldung::Vorschau(p.id.clone(), en, ci));
                    }
                }
                let _ = std::fs::write(o.join("liste.json"), serde_json::to_vec(&liste).unwrap_or_default());
                if let Ok(b) = netz::projektdatei(&p.repo, "icon.png", 4 << 20) {
                    let _ = std::fs::write(o.join("icon"), b);
                }
                let _ = std::fs::write(marke, env!("CARGO_PKG_VERSION"));
            });
        }
    }

    /// Holt ein großes Bild, falls es noch nicht da oder unterwegs ist.
    fn gross_holen(&mut self, id: &str, nr: usize) {
        let en = self.s.englisch;
        let Some(pfad) = self.listen.get(id).and_then(|l| l.get(nr)).cloned() else { return };
        let Some(repo) = self.progs.iter().find(|p| p.id == id).map(|p| p.repo.clone()) else { return };
        if !self.unterwegs.insert((id.to_string(), nr)) {
            return;
        }
        let id = id.to_string();
        self.faden(move |send| {
            let d = Self::bildordner(&id, en).join("gross").join(dateiname(&pfad));
            let b = std::fs::read(&d).ok().or_else(|| {
                let b = netz::projektdatei(&repo, &pfad, 20 << 20).ok()?;
                let _ = d.parent().map(std::fs::create_dir_all);
                let _ = std::fs::write(&d, &b);
                Some(b)
            });
            send(Meldung::Gross(id, en, nr, b.and_then(|b| bild(&b, 2048))));
        });
    }

    fn paket(&self, id: &str) -> Option<(Asset, Art, String)> {
        let r = self.s.releases.get(id)?.as_ref()?;
        let sys = if id == HUB_ID && std::env::var_os("APPIMAGE").is_some() { System::AndereLinux } else { self.sys };
        katalog::passendes_paket(&r.assets, sys, &self.distro, id == HUB_ID && system::portabel()).map(|(a, k)| (a, k, r.tag.clone()))
    }
    fn stand(&self, id: &str) -> Stand {
        let paket = self.paket(id);
        if let Some(i) = self.bestand.get(id) {
            return match paket {
                Some((_, _, tag)) if katalog::update_noetig(&i.version, &tag, self.s.merker.get(id)) => Stand::Update,
                Some(_) => Stand::Aktuell,
                None => Stand::NurInstalliert,
            };
        }
        match (paket, self.s.releases.get(id)) {
            (Some(_), _) => Stand::Bereit,
            (None, Some(Some(r))) if !r.assets.is_empty() => Stand::KeinPaket,
            (None, None) if self.prueft => Stand::Laedt,
            _ => Stand::Fehlt,
        }
    }
    fn hub_update(&self) -> Option<String> {
        let (_, _, tag) = self.paket(HUB_ID)?;
        katalog::update_noetig(env!("CARGO_PKG_VERSION"), &tag, None).then_some(tag)
    }

    fn einreihen(&mut self, ids: impl IntoIterator<Item = String>) {
        for id in ids {
            if !self.laeufe.contains_key(&id) {
                self.fehler.remove(&id);
                self.laeufe.insert(id.clone(), Lauf::Wartet);
                self.abbruch.insert(id.clone(), Abbruch::default());
                self.auswahl.remove(&id);
                self.schlange.push(id);
            }
        }
        self.weiter();
    }

    /// Lädt alle wartenden Programme und installiert sie danach in einem Rutsch.
    fn weiter(&mut self) {
        if self.aktiv || self.schlange.is_empty() {
            return;
        }
        let ids = std::mem::take(&mut self.schlange);
        let mut arbeit = vec![];
        for id in ids {
            let name = if id == HUB_ID { "NatorWorks Hub".to_string() } else { self.progs.iter().find(|p| p.id == id).map(|p| p.name.clone()).unwrap_or_default() };
            match (self.paket(&id), self.abbruch.get(&id)) {
                (Some(p), Some(a)) => arbeit.push((id, name, p, a.clone())),
                _ => drop(self.laeufe.remove(&id)),
            }
        }
        if arbeit.is_empty() {
            return;
        }
        self.aktiv = true;
        let en = self.s.englisch;
        self.faden(move |send| {
            let ordner = system::cache().join("downloads");
            let mut auf = vec![];
            for (id, name, (asset, art, tag), ab) in arbeit {
                if ab.ist() {
                    send(Meldung::Fertig(id, None));
                    continue;
                }
                let mut letzte = std::time::Instant::now();
                send(Meldung::Lauf(id.clone(), Lauf::Laedt(0, asset.size)));
                let r = netz::laden(&asset, &ordner.join(&id), &ab, |n| {
                    if letzte.elapsed() > Duration::from_millis(80) {
                        letzte = std::time::Instant::now();
                        send(Meldung::Lauf(id.clone(), Lauf::Laedt(n, asset.size)));
                    }
                });
                match r {
                    Ok(datei) => {
                        send(Meldung::Lauf(id.clone(), Lauf::Installiert));
                        auf.push(Auftrag { id, name, datei, art, tag });
                    }
                    Err(Fehler::Abgebrochen) => send(Meldung::Fertig(id, None)),
                    Err(e) => send(Meldung::Fehler(id, fehlertext(&e, en))),
                }
            }
            if !auf.is_empty() {
                let _sperre = PAKETE.lock().unwrap_or_else(|e| e.into_inner());
                for (a, r) in auf.iter().zip(system::installieren(&auf)) {
                    match r {
                        Ok(m) => send(Meldung::Fertig(a.id.clone(), Some(m))),
                        Err(e) => send(Meldung::Fehler(a.id.clone(), systext(&e, en))),
                    }
                }
            }
            // Das Windows-Setup des Hubs läuft noch und braucht seine Datei.
            if system::portabel() || !(cfg!(windows) && auf.iter().any(|a| a.id == HUB_ID)) {
                let _ = std::fs::remove_dir_all(&ordner);
            }
            send(Meldung::AuftragEnde);
        });
    }

    fn entfernen(&mut self, id: String) {
        let (Some(i), Some(p)) = (self.bestand.get(&id).cloned(), self.progs.iter().find(|p| p.id == id)) else { return };
        let (name, en) = (p.name.clone(), self.s.englisch);
        self.fehler.remove(&id);
        self.laeufe.insert(id.clone(), Lauf::WartetWeg);
        let ab = Abbruch::default();
        self.abbruch.insert(id.clone(), ab.clone());
        self.faden(move |send| {
            let _sperre = PAKETE.lock().unwrap_or_else(|e| e.into_inner());
            if ab.ist() {
                return;
            }
            send(Meldung::Lauf(id.clone(), Lauf::Entfernt));
            match system::entfernen(&id, &name, &i) {
                Ok(()) => send(Meldung::Fertig(id, None)),
                Err(e) => send(Meldung::Fehler(id, systext(&e, en))),
            }
            send(Meldung::EntferntEnde);
        });
    }

    fn post(&mut self, ctx: &Context) {
        while let Ok(m) = self.rx.try_recv() {
            match m {
                Meldung::Katalog(t) => {
                    if let Some(p) = katalog::lesen(&t) {
                        self.progs = p;
                        self.s.katalog = t;
                    }
                }
                Meldung::Release(id, Ok(r)) => drop(self.s.releases.insert(id, r)),
                Meldung::Release(_, Err(e)) => self.pruef_fehler = Some(e),
                Meldung::GeprueftFertig => {
                    self.prueft = false;
                    if self.pruef_fehler.is_none() {
                        self.s.geprueft = jetzt();
                    }
                    self.speichern();
                    self.bestand_lesen();
                }
                Meldung::Bestand(b) => self.bestand = b,
                Meldung::Lauf(id, l) => drop(self.laeufe.insert(id, l)),
                Meldung::Fertig(id, m) => {
                    self.laeufe.remove(&id);
                    if let Some(m) = m {
                        if id == HUB_ID {
                            self.hub_neu = true;
                            if cfg!(windows) {
                                ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                            }
                        } else {
                            self.s.merker.insert(id, m);
                        }
                        self.speichern();
                    }
                }
                Meldung::Fehler(id, t) => {
                    self.laeufe.remove(&id);
                    self.fehler.insert(id, t);
                }
                Meldung::EntferntEnde => self.bestand_lesen(),
                Meldung::AuftragEnde => {
                    self.aktiv = false;
                    self.bestand_lesen();
                    self.weiter();
                }
                // Nach einem Sprachwechsel können noch Bilder der anderen Sprache eintreffen.
                Meldung::Vorschau(_, en, _) | Meldung::Liste(_, en, _) | Meldung::Gross(_, en, ..) if en != self.s.englisch => {}
                Meldung::Vorschau(id, _, b) => drop(self.vorschau.insert(id.clone(), ctx.load_texture(format!("{id}-klein"), b, glatt()))),
                Meldung::Liste(id, _, l) => drop(self.listen.insert(id, l)),
                Meldung::Gross(id, _, nr, b) => {
                    self.unterwegs.remove(&(id.clone(), nr));
                    if let Some(g) = self.gross.as_mut().filter(|g| g.id == id) {
                        g.bilder.insert(nr, b.map(|b| ctx.load_texture(format!("{id}-{nr}"), b, glatt())));
                    }
                }
                Meldung::Symbol(id, b) => drop(self.symbole.insert(id.clone(), ctx.load_texture(id, b, glatt()))),
            }
        }
    }

    fn sym(&mut self, id: &str) -> TextureHandle {
        if let Some(t) = self.symbole.get(id) {
            return t.clone();
        }
        let b = bild(symbol(id).or(symbol("hub")).unwrap(), 128).unwrap();
        let t = self.ctx.load_texture(id, b, glatt());
        self.symbole.insert(id.into(), t.clone());
        t
    }

    fn zeigt(&self, p: &Programm) -> bool {
        match self.ansicht {
            Ansicht::Alle => true,
            Ansicht::Installiert => self.bestand.contains_key(&p.id),
            Ansicht::Updates => self.stand(&p.id) == Stand::Update,
            Ansicht::Gruppe(g) => p.gruppe == g,
        }
    }
}

/// Bilderliste eines Projekts und das erste Bild: zuerst screenshots/1.png, 2.png … (auch .jpg),
/// sonst die Bilder, die auf der Projektseite (README) gezeigt werden.
fn bilder_suchen(repo: &str, en: bool) -> Result<(Vec<String>, Option<Vec<u8>>), Fehler> {
    let eine = |pfad: &str| match netz::projektdatei(repo, pfad, 20 << 20) {
        Ok(b) => Ok(Some(b)),
        Err(Fehler::Http(404)) => Ok(None),
        Err(e) => Err(e),
    };
    let (mut v, mut erstes) = (vec![], None);
    for n in 1..=MAX_SHOTS {
        let mut da = false;
        for e in ["png", "jpg"] {
            let pfad = format!("screenshots/{n}.{e}");
            if let Some(b) = eine(&pfad)? {
                erstes.get_or_insert(b);
                v.push(pfad);
                da = true;
                break;
            }
        }
        if !da {
            break;
        }
    }
    if !v.is_empty() {
        return Ok((v, erstes));
    }
    for readme in [if en { "README.en.md" } else { "README.de.md" }, "README.md"] {
        let Some(t) = eine(readme)? else { continue };
        v = katalog::readme_bilder(&String::from_utf8_lossy(&t), en);
        v.truncate(MAX_SHOTS);
        // Das erste Bild soll das Programm zeigen: kleine Bilder sind Symbole oder Abzeichen.
        while let Some(p) = v.first() {
            match eine(p)?.filter(|b| gross_genug(b)) {
                Some(b) => return Ok((v, Some(b))),
                None => drop(v.remove(0)),
            }
        }
    }
    Ok((v, None))
}
fn dateiname(pfad: &str) -> String {
    pfad.chars().map(|c| if c.is_ascii_alphanumeric() || ".-_".contains(c) { c } else { '_' }).collect()
}
/// Kleine Fassung für die Karte: als Datei für den nächsten Start und gleich zum Anzeigen.
fn verkleinern(b: &[u8]) -> Option<(Vec<u8>, ColorImage)> {
    let i = image::load_from_memory(b).ok()?.resize(640, 640, image::imageops::FilterType::CatmullRom).to_rgb8();
    let mut o = vec![];
    image::codecs::jpeg::JpegEncoder::new_with_quality(&mut o, 85).encode_image(&i).ok()?;
    Some((o, ColorImage::from_rgb([i.width() as usize, i.height() as usize], &i)))
}
fn gross_genug(b: &[u8]) -> bool {
    image::ImageReader::new(std::io::Cursor::new(b)).with_guessed_format().ok().and_then(|r| r.into_dimensions().ok()).is_some_and(|(w, _)| w >= 500)
}
fn glatt() -> egui::TextureOptions {
    egui::TextureOptions { mipmap_mode: Some(egui::TextureFilter::Linear), ..egui::TextureOptions::LINEAR }
}
fn fehlertext(f: &Fehler, en: bool) -> String {
    let t = |d: &str, e: &str| if en { e.to_string() } else { d.to_string() };
    match f {
        Fehler::KeineVerbindung => t("Keine Verbindung zu GitHub. Bitte die Internetverbindung prüfen und noch einmal versuchen.", "Could not reach GitHub. Please check your internet connection and try again."),
        Fehler::Limit => t("GitHub erlaubt nur eine begrenzte Zahl von Abfragen pro Stunde. Bitte später noch einmal prüfen.", "GitHub limits the number of requests per hour. Please check again later."),
        Fehler::Http(s) => t(&format!("GitHub hat die Anfrage abgelehnt (Fehler {s}). Bitte später noch einmal versuchen."), &format!("GitHub rejected the request (error {s}). Please try again later.")),
        Fehler::Pruefsumme => t("Die Datei kam beschädigt an und wurde nicht installiert. Bitte noch einmal versuchen.", "The download was damaged and has not been installed. Please try again."),
        Fehler::OhnePruefsumme => t("Für diese Datei gibt es keine Prüfsumme. Sie wurde zur Sicherheit nicht installiert.", "This file has no checksum. For safety, it has not been installed."),
        Fehler::Abgebrochen => t("Abgebrochen.", "Cancelled."),
        Fehler::Datei(e) => t(&format!("Die Datei konnte nicht gespeichert werden: {e}"), &format!("The file could not be saved: {e}")),
        Fehler::Ungueltig => t("GitHub hat eine unverständliche Antwort geschickt. Bitte später noch einmal versuchen.", "GitHub sent an unreadable reply. Please try again later."),
    }
}
fn systext(f: &SysFehler, en: bool) -> String {
    match (f, en) {
        (SysFehler::Abgelehnt, false) => "Es wurde nichts geändert, weil die Freigabe fehlt.".into(),
        (SysFehler::Abgelehnt, true) => "Nothing was changed because permission was not given.".into(),
        (SysFehler::KeinPkexec, false) => "Die Passwortabfrage fehlt auf diesem System. Bitte das Paket „pkexec“ oder „polkit“ installieren.".into(),
        (SysFehler::KeinPkexec, true) => "This system has no password prompt. Please install the package “pkexec” or “polkit”.".into(),
        (SysFehler::Fehlgeschlagen(e), false) => format!("Das hat nicht geklappt. {e}").trim().into(),
        (SysFehler::Fehlgeschlagen(e), true) => format!("That did not work. {e}").trim().into(),
    }
}

fn stil(ctx: &Context) {
    let mut f = egui::FontDefinitions::default();
    let n = |b: &'static [u8]| std::sync::Arc::new(egui::FontData::from_static(b));
    f.font_data.insert("barlow".into(), n(include_bytes!("../assets/barlow-400.ttf")));
    f.font_data.insert("barlow-fett".into(), n(include_bytes!("../assets/barlow-600.ttf")));
    let ersatz = f.families[&FontFamily::Proportional].clone();
    for (fam, name) in [(FontFamily::Proportional, "barlow"), (FontFamily::Name("fett".into()), "barlow-fett")] {
        let mut v = vec![name.to_string()];
        v.extend(ersatz.clone());
        f.families.insert(fam, v);
    }
    ctx.set_fonts(f);
    ctx.set_theme(egui::Theme::Dark);
    ctx.style_mut_of(egui::Theme::Dark, |s| {
        s.text_styles.insert(egui::TextStyle::Body, FontId::proportional(15.5));
        s.text_styles.insert(egui::TextStyle::Button, FontId::proportional(15.5));
        s.spacing.button_padding = vec2(14.0, 7.0);
        s.spacing.item_spacing = vec2(8.0, 6.0);
        s.interaction.selectable_labels = false;
        let v = &mut s.visuals;
        v.panel_fill = GRUND;
        v.window_fill = KARTE;
        v.window_stroke = Stroke::new(1.0_f32, RAND);
        v.window_corner_radius = CornerRadius::same(12);
        v.override_text_color = None;
        v.extreme_bg_color = SEITE;
        v.selection.bg_fill = GELB;
        v.selection.stroke = Stroke::new(1.5_f32, DUNKEL);
        v.hyperlink_color = GELB;
        for (w, bg, st) in [(&mut v.widgets.noninteractive, KARTE, RAND), (&mut v.widgets.inactive, Color32::from_rgb(0x37, 0x42, 0x47), Color32::TRANSPARENT), (&mut v.widgets.hovered, Color32::from_rgb(0x45, 0x52, 0x58), Color32::TRANSPARENT), (&mut v.widgets.active, Color32::from_rgb(0x30, 0x3a, 0x3f), GELB)] {
            w.bg_fill = bg;
            w.weak_bg_fill = bg;
            w.bg_stroke = Stroke::new(1.0_f32, st);
            w.fg_stroke = Stroke::new(1.5_f32, TEXT);
            w.corner_radius = CornerRadius::same(8);
            w.expansion = 0.0;
        }
    });
}

fn hauptknopf(ui: &mut Ui, t: &str) -> egui::Response {
    ui.add(egui::Button::new(RichText::new(t).font(fett(15.5)).color(DUNKEL)).fill(GELB)).on_hover_cursor(egui::CursorIcon::PointingHand)
}
fn knopf(ui: &mut Ui, t: &str) -> egui::Response {
    ui.button(t).on_hover_cursor(egui::CursorIcon::PointingHand)
}
/// Bild vollständig in das Feld einpassen, ohne etwas abzuschneiden.
fn einpassen(ui: &Ui, t: &TextureHandle, r: Rect) {
    let g = t.size_vec2();
    ui.painter().rect_filled(r, 8.0, SEITE);
    egui::Image::new(t).corner_radius(CornerRadius::same(6)).paint_at(ui, Rect::from_center_size(r.center(), g * (r.width() / g.x).min(r.height() / g.y)));
}

impl Hub {
    fn seite(&mut self, ui: &mut Ui) {
        ui.add_space(6.0);
        let logo = self.sym(HUB_ID);
        ui.horizontal(|ui| {
            ui.add(egui::Image::new(&logo).fit_to_exact_size(Vec2::splat(38.0)));
            ui.vertical(|ui| {
                ui.spacing_mut().item_spacing.y = 0.0;
                ui.label(RichText::new("NatorWorks").font(fett(18.0)).color(TEXT));
                ui.label(RichText::new("Hub").color(LEISE));
            });
        });
        ui.add_space(16.0);
        let updates = self.progs.iter().filter(|p| self.stand(&p.id) == Stand::Update).count();
        let inst = self.progs.iter().filter(|p| self.bestand.contains_key(&p.id)).count();
        for (a, t, n) in [
            (Ansicht::Alle, self.t("Alle Programme", "All programs"), self.progs.len()),
            (Ansicht::Installiert, self.t("Installiert", "Installed"), inst),
            (Ansicht::Updates, "Updates", updates),
        ] {
            self.navi(ui, a, t, Some(n), a == Ansicht::Updates && n > 0);
        }
        ui.add_space(14.0);
        for (g, t) in [("astro", self.t("Astrofotografie", "Astrophotography")), ("foto", self.t("Fotobearbeitung", "Photo editing")), ("werkstatt", self.t("Werkstatt", "Workshop"))] {
            self.navi(ui, Ansicht::Gruppe(g), t, None, false);
        }
        ui.with_layout(Layout::bottom_up(Align::Min), |ui| {
            ui.add_space(6.0);
            ui.horizontal(|ui| {
                for (en, t) in [(false, "Deutsch"), (true, "English")] {
                    let an = self.s.englisch == en;
                    let b = egui::Button::new(RichText::new(t).size(14.0).color(if an { TEXT } else { LEISE })).fill(if an { KARTE } else { SEITE });
                    if ui.add(b).clicked() && !an {
                        self.s.englisch = en;
                        self.fehler.clear();
                        self.speichern();
                        self.unterwegs.clear();
                        self.bilder_laden(false);
                    }
                }
            });
            if ui.add(egui::Button::new(RichText::new(self.t("Über den Hub", "About Hub")).color(LEISE)).fill(SEITE)).clicked() {
                self.dialog = Some(Dialog::Ueber);
            }
            let cup = self.sym("cup");
            let b = egui::Button::image_and_text(egui::Image::new(&cup).fit_to_exact_size(Vec2::splat(22.0)), self.t("Kaffee spendieren", "Buy me a coffee"));
            if ui.add(b).on_hover_text(self.t("Öffnet PayPal im Browser", "Opens PayPal in your browser")).clicked() {
                system::oeffnen(SPENDE);
            }
        });
    }

    fn navi(&mut self, ui: &mut Ui, a: Ansicht, t: &str, n: Option<usize>, wichtig: bool) {
        let an = self.ansicht == a;
        let (r, resp) = ui.allocate_exact_size(vec2(ui.available_width(), 36.0), Sense::click());
        resp.widget_info(|| egui::WidgetInfo::selected(egui::WidgetType::Button, true, an, t));
        let p = ui.painter();
        if an || resp.hovered() || resp.has_focus() {
            p.rect_filled(r, 8.0, if an { KARTE } else { GRUND });
        }
        p.text(r.left_center() + vec2(12.0, 0.0), Align2::LEFT_CENTER, t, if an { fett(15.5) } else { FontId::proportional(15.5) }, if an { TEXT } else { LEISE });
        if let Some(n) = n {
            let c = r.right_center() - vec2(20.0, 0.0);
            if wichtig {
                p.circle_filled(c, 11.0, GELB);
            }
            p.text(c, Align2::CENTER_CENTER, n, fett(14.0), if wichtig { DUNKEL } else { LEISE });
        }
        if resp.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
            self.ansicht = a;
        }
    }

    fn kopf(&mut self, ui: &mut Ui) {
        let titel = match self.ansicht {
            Ansicht::Alle => self.t("Alle Programme", "All programs"),
            Ansicht::Installiert => self.t("Installiert", "Installed"),
            Ansicht::Updates => "Updates",
            Ansicht::Gruppe("astro") => self.t("Astrofotografie", "Astrophotography"),
            Ansicht::Gruppe("foto") => self.t("Fotobearbeitung", "Photo editing"),
            Ansicht::Gruppe(_) => self.t("Werkstatt", "Workshop"),
        };
        let frei = |h: &Hub, s: Stand| -> Vec<String> { h.progs.iter().filter(|p| h.zeigt(p) && h.stand(&p.id) == s && !h.laeufe.contains_key(&p.id)).map(|p| p.id.clone()).collect() };
        let (upd, neu) = (frei(self, Stand::Update), frei(self, Stand::Bereit));
        ui.horizontal(|ui| {
            ui.label(RichText::new(titel).font(fett(25.0)).color(TEXT));
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if !self.auswahl.is_empty() {
                    let t = format!("{} ({})", self.t("Auswahl installieren", "Install selected"), self.auswahl.len());
                    if hauptknopf(ui, &t).clicked() {
                        let v: Vec<_> = self.progs.iter().map(|p| p.id.clone()).filter(|i| self.auswahl.contains(i)).collect();
                        self.einreihen(v);
                    }
                } else if !upd.is_empty() {
                    if hauptknopf(ui, self.t("Alle aktualisieren", "Update all")).clicked() {
                        self.einreihen(upd);
                    }
                } else if neu.len() > 1 && hauptknopf(ui, self.t("Alle installieren", "Install all")).clicked() {
                    self.einreihen(neu);
                }
                if self.prueft {
                    ui.label(RichText::new(self.t("Suche nach Updates …", "Checking for updates …")).color(LEISE));
                    ui.spinner();
                } else if knopf(ui, self.t("Nach Updates suchen", "Check for updates")).clicked() {
                    self.pruefen();
                    self.bilder_laden(true);
                }
            });
        });
        ui.add_space(4.0);
        if let Some(f) = self.pruef_fehler.clone().filter(|_| !self.prueft) {
            streifen(ui, ROT, |ui| {
                ui.add(egui::Label::new(RichText::new(fehlertext(&f, self.s.englisch)).color(TEXT)).wrap());
            });
        }
        if self.hub_neu {
            streifen(ui, GRUEN, |ui| {
                ui.label(RichText::new(self.t("Der Hub wurde aktualisiert.", "Hub has been updated.")).color(TEXT));
                if self.laeufe.is_empty() && hauptknopf(ui, self.t("Neu starten", "Restart")).clicked() {
                    system::neustart();
                    ui.ctx().send_viewport_cmd(egui::ViewportCommand::Close);
                }
            });
        } else if let Some(tag) = self.hub_update() {
            streifen(ui, GELB, |ui| {
                if let Some(l) = self.laeufe.get(HUB_ID).cloned() {
                    self.fortschritt(ui, HUB_ID, &l);
                } else {
                    ui.label(RichText::new(format!("{} {}", self.t("Neue Version des Hubs:", "New version of Hub:"), tag)).color(TEXT));
                    if hauptknopf(ui, self.t("Hub aktualisieren", "Update Hub")).clicked() {
                        self.einreihen([HUB_ID.to_string()]);
                    }
                    if let Some(f) = self.fehler.get(HUB_ID) {
                        ui.add(egui::Label::new(RichText::new(f).color(ROT)).wrap());
                    }
                }
            });
        }
        ui.add_space(6.0);
    }

    fn fortschritt(&mut self, ui: &mut Ui, id: &str, l: &Lauf) {
        let mut stopp = false;
        match l {
            Lauf::Wartet => {
                ui.label(RichText::new(self.t("Wartet …", "Waiting …")).color(LEISE));
                stopp = true;
            }
            Lauf::WartetWeg => {
                ui.label(RichText::new(self.t("Wird nach der laufenden Installation deinstalliert …", "Will be uninstalled after the current installation …")).color(LEISE));
                stopp = true;
            }
            Lauf::Laedt(n, g) => {
                let a = *n as f32 / (*g).max(1) as f32;
                let (r, _) = ui.allocate_exact_size(vec2(150.0, 8.0), Sense::hover());
                ui.painter().rect_filled(r, 4.0, SEITE);
                ui.painter().rect_filled(Rect::from_min_size(r.min, vec2((r.width() * a).max(8.0), 8.0)), 4.0, GELB);
                ui.label(RichText::new(format!("{} {} / {}", self.t("Lädt", "Loading"), groesse(*n), groesse(*g))).color(LEISE));
                stopp = true;
            }
            Lauf::Installiert => {
                ui.spinner();
                ui.label(RichText::new(self.t("Wird installiert …", "Installing …")).color(LEISE));
            }
            Lauf::Entfernt => {
                ui.spinner();
                ui.label(RichText::new(self.t("Wird deinstalliert …", "Uninstalling …")).color(LEISE));
            }
        }
        if stopp && knopf(ui, self.t("Abbrechen", "Cancel")).clicked() {
            if let Some(a) = self.abbruch.get(id) {
                a.setzen();
            }
            if matches!(l, Lauf::WartetWeg) || self.schlange.iter().any(|x| x == id) {
                self.schlange.retain(|x| x != id);
                self.laeufe.remove(id);
            }
        }
    }

    fn karte(&mut self, ui: &mut Ui, p: &Programm) {
        let stand = self.stand(&p.id);
        let en = self.s.englisch;
        Frame::new().fill(KARTE).corner_radius(CornerRadius::same(12)).inner_margin(Margin::same(14)).show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal_top(|ui| {
                let b = (ui.available_width() * 0.32).clamp(180.0_f32, 290.0);
                self.vorschau(ui, p, vec2(b, b * 0.625));
                ui.add_space(10.0);
                ui.vertical(|ui| {
                    let ic = self.sym(&p.id);
                    ui.horizontal(|ui| {
                        ui.add(egui::Image::new(&ic).fit_to_exact_size(Vec2::splat(40.0)));
                        ui.vertical(|ui| {
                            ui.spacing_mut().item_spacing.y = 1.0;
                            ui.label(RichText::new(&p.name).font(fett(19.0)).color(TEXT));
                            ui.add(egui::Label::new(RichText::new(if en { &p.kurz.en } else { &p.kurz.de }).color(LEISE)).truncate());
                        });
                    });
                    ui.add_space(4.0);
                    ui.add(egui::Label::new(RichText::new(if en { &p.info.en } else { &p.info.de }).color(TEXT)).wrap());
                    ui.add_space(6.0);
                    self.aktionen(ui, p, stand);
                    if let Some(f) = self.fehler.get(&p.id) {
                        ui.add(egui::Label::new(RichText::new(f).color(ROT)).wrap());
                    }
                });
            });
        });
        ui.add_space(4.0);
    }

    fn vorschau(&mut self, ui: &mut Ui, p: &Programm, g: Vec2) {
        let (r, resp) = ui.allocate_exact_size(g, Sense::click());
        match self.vorschau.get(&p.id) {
            Some(t) => {
                einpassen(ui, t, r);
                let hell = resp.hovered() || resp.has_focus();
                ui.painter().rect_stroke(r, 8.0, Stroke::new(if hell { 2.0_f32 } else { 1.0 }, if hell { GELB } else { RAND }), StrokeKind::Inside);
                let n = self.listen.get(&p.id).map_or(0, Vec::len);
                if n > 1 {
                    let m = Rect::from_min_size(r.right_bottom() - vec2(50.0, 30.0), vec2(42.0, 22.0));
                    ui.painter().rect_filled(m, 6.0, Color32::from_black_alpha(190));
                    ui.painter().text(m.center(), Align2::CENTER_CENTER, format!("1 / {n}"), FontId::proportional(13.0), Color32::WHITE);
                }
                if resp.on_hover_cursor(egui::CursorIcon::ZoomIn).on_hover_text(self.t("Zum Vergrößern anklicken", "Click to enlarge")).clicked() {
                    self.gross = Some(Gross { id: p.id.clone(), nr: 0, bilder: HashMap::new() });
                }
            }
            None => {
                ui.painter().rect_filled(r, 8.0, SEITE);
                ui.painter().text(r.center(), Align2::CENTER_CENTER, self.t("Screenshot folgt", "Screenshot to follow"), FontId::proportional(14.5), LEISE);
            }
        }
    }

    fn aktionen(&mut self, ui: &mut Ui, p: &Programm, stand: Stand) {
        let id = p.id.clone();
        ui.spacing_mut().interact_size.y = 34.0;
        ui.horizontal_wrapped(|ui| {
            if let Some(l) = self.laeufe.get(&id).cloned() {
                return self.fortschritt(ui, &id, &l);
            }
            let paket = self.paket(&id);
            let info = |ui: &mut Ui, t: String, c: Color32| drop(ui.label(RichText::new(t).color(c)));
            let version = |v: &str| v.trim_start_matches(['v', 'V']).to_string();
            match stand {
                Stand::Bereit | Stand::Update => {
                    let (a, _, tag) = paket.unwrap();
                    let neu = stand == Stand::Bereit;
                    if hauptknopf(ui, if neu { self.t("Installieren", "Install") } else { self.t("Aktualisieren", "Update") }).clicked() {
                        self.einreihen([id.clone()]);
                    }
                    if !neu {
                        self.oeffnen_entfernen(ui, p);
                    }
                    if neu {
                    let mut an = self.auswahl.contains(&id);
                    let gewaehlt = ui.scope(|ui| {
                        let v = &mut ui.visuals_mut().widgets;
                        for w in [&mut v.inactive, &mut v.hovered] {
                            w.corner_radius = CornerRadius::same(4);
                            w.bg_fill = if an { GELB } else { SEITE };
                            w.bg_stroke = Stroke::new(1.5_f32, if an { GELB } else { LEISE });
                            w.fg_stroke = Stroke::new(2.5_f32, DUNKEL);
                        }
                        ui.spacing_mut().icon_width = 18.0;
                        ui.checkbox(&mut an, RichText::new(self.t("Auswählen", "Select")).color(LEISE)).changed()
                    }).inner;
                    if gewaehlt {
                        if an {
                            self.auswahl.insert(id.clone());
                        } else {
                            self.auswahl.remove(&id);
                        }
                    }
                    }
                    let alt = self.bestand.get(&id).map(|i| format!("{} {} {} ", self.t("Von", "From"), ohne_paketnr(&i.version), self.t("auf", "to")));
                    let t = match alt {
                        Some(alt) => format!("{alt}{}", version(&tag)),
                        None => format!("Version {}, {}", version(&tag), groesse(a.size)),
                    };
                    info(ui, t, if neu { LEISE } else { GELB });
                }
                Stand::Aktuell | Stand::NurInstalliert => {
                    self.oeffnen_entfernen(ui, p);
                    let v = ohne_paketnr(&self.bestand[&id].version).to_string();
                    let t = if stand == Stand::Aktuell { format!("Version {v}, {}", self.t("aktuell", "up to date")) } else { format!("Version {v}") };
                    info(ui, t, if stand == Stand::Aktuell { GRUEN } else { LEISE });
                }
                Stand::KeinPaket => info(ui, if self.sys == System::Windows { self.t("Keine Fassung für Windows", "No version for Windows").into() } else { self.t("Kein passendes Paket für dieses Linux", "No package for this Linux system").into() }, LEISE),
                Stand::Laedt => info(ui, self.t("Wird geprüft …", "Checking …").into(), LEISE),
                Stand::Fehlt => info(ui, if self.s.releases.contains_key(&id) { self.t("Noch nicht verfügbar", "Not available yet").into() } else { self.t("Noch nicht geprüft", "Not checked yet").into() }, LEISE),
            }
            if self.s.releases.get(&id).and_then(|r| r.as_ref()).is_some_and(|r| !r.notes.trim().is_empty()) && ui.link(self.t("Was ist neu?", "What’s new?")).clicked() {
                self.dialog = Some(Dialog::Neues(id));
            }
        });
    }

    fn oeffnen_entfernen(&mut self, ui: &mut Ui, p: &Programm) {
        if knopf(ui, self.t("Öffnen", "Open")).clicked() {
            self.fehler.remove(&p.id);
            if system::starten(&p.id, &p.name, &self.bestand[&p.id]).is_err() {
                self.fehler.insert(p.id.clone(), self.t("Das Programm ließ sich nicht öffnen. Bitte über das Startmenü versuchen.", "The program could not be opened. Please try the start menu.").into());
            }
        }
        if knopf(ui, self.t("Deinstallieren", "Uninstall")).clicked() {
            self.dialog = Some(Dialog::Entfernen(p.id.clone()));
        }
    }

    fn dialoge(&mut self, ctx: &Context) {
        let Some(d) = &self.dialog else { return };
        let mut zu = false;
        let mut weg = None;
        let name = |id: &str| self.progs.iter().find(|p| p.id == id).map(|p| p.name.clone()).unwrap_or_default();
        let m = egui::Modal::new("dialog".into()).frame(Frame::new().fill(KARTE).corner_radius(CornerRadius::same(12)).inner_margin(Margin::same(22)).stroke(Stroke::new(1.0_f32, RAND))).show(ctx, |ui| {
            ui.set_width((ctx.screen_rect().width() - 100.0).min(500.0));
            let titel = |ui: &mut Ui, t: String| {
                ui.label(RichText::new(t).font(fett(20.0)).color(TEXT));
                ui.add_space(4.0);
            };
            let text = |ui: &mut Ui, t: &str| drop(ui.add(egui::Label::new(RichText::new(t).color(TEXT)).wrap()));
            match d {
                Dialog::Entfernen(id) => {
                    titel(ui, if self.s.englisch { format!("Uninstall {}?", name(id)) } else { format!("{} deinstallieren?", name(id)) });
                    text(ui, self.t("Das Programm wird deinstalliert. Deine Bilder und Projekte bleiben erhalten.", "The program will be uninstalled. Your pictures and projects are kept."));
                    ui.add_space(12.0);
                    ui.horizontal(|ui| {
                        if hauptknopf(ui, self.t("Deinstallieren", "Uninstall")).clicked() {
                            weg = Some(id.clone());
                        }
                        zu |= knopf(ui, self.t("Behalten", "Keep")).clicked();
                    });
                }
                Dialog::Neues(id) => {
                    let r = self.s.releases.get(id).and_then(|r| r.as_ref());
                    titel(ui, format!("{} {}", name(id), r.map(|r| r.tag.trim_start_matches('v')).unwrap_or("")));
                    egui::ScrollArea::vertical().max_height(ctx.screen_rect().height() - 260.0).show(ui, |ui| {
                        ui.set_width(ui.available_width());
                        text(ui, &klartext(r.map(|r| r.notes.as_str()).unwrap_or("")));
                    });
                    ui.add_space(12.0);
                    zu |= knopf(ui, self.t("Schließen", "Close")).clicked();
                }
                Dialog::Ueber => {
                    titel(ui, format!("NatorWorks Hub {}", env!("CARGO_PKG_VERSION")));
                    text(ui, self.t("Ein Projekt von Sascha Pape", "A project by Sascha Pape"));
                    text(ui, "© 2026 Sascha Pape");
                    ui.add_space(8.0);
                    text(ui, self.t("Freie Software unter der GNU General Public License, Version 3 oder neuer. Es gibt keine Garantie.", "Free software under the GNU General Public License, version 3 or later. It comes without any warranty."));
                    ui.add_space(8.0);
                    text(ui, self.t("Der Hub verbindet sich nur mit GitHub, um Versionen, Screenshots und Programme zu laden.", "Hub only connects to GitHub to load version details, screenshots and programs."));
                    ui.add_space(12.0);
                    ui.horizontal(|ui| {
                        zu |= knopf(ui, self.t("Schließen", "Close")).clicked();
                        if ui.link(self.t("NatorWorks auf GitHub", "NatorWorks on GitHub")).clicked() {
                            system::oeffnen("https://github.com/NatorWorks");
                        }
                    });
                }
            }
        });
        if zu || m.should_close() || weg.is_some() {
            self.dialog = None;
        }
        if let Some(id) = weg {
            self.entfernen(id);
        }
    }

    fn grossbild(&mut self, ctx: &Context) {
        let Some((id, nr)) = self.gross.as_ref().map(|g| (g.id.clone(), g.nr)) else { return };
        let n = self.listen.get(&id).map_or(0, Vec::len).max(1);
        // Das gezeigte und das nächste Bild holen, damit das Blättern flott geht.
        for k in [nr, (nr + 1) % n] {
            if self.gross.as_ref().is_some_and(|g| !g.bilder.contains_key(&k)) {
                self.gross_holen(&id, k);
            }
        }
        let klein = self.vorschau.get(&id).cloned().filter(|_| nr == 0);
        let Some(g) = &mut self.gross else { return };
        g.nr = g.nr.min(n - 1);
        let stand = g.bilder.get(&nr).cloned();
        let bild = stand.clone().flatten().or(klein);
        let titel = self.progs.iter().find(|p| p.id == g.id).map(|p| p.name.clone()).unwrap_or_default();
        let alles = ctx.screen_rect();
        let (mut zu, mut schritt) = (false, 0i32);
        egui::Area::new("grossbild".into()).order(egui::Order::Foreground).fixed_pos(alles.min).show(ctx, |ui| {
            let r = ui.allocate_rect(alles, Sense::click());
            let p = ui.painter().clone();
            p.rect_filled(alles, 0.0, Color32::from_black_alpha(225));
            let feld = Rect::from_min_max(alles.min + vec2(if n > 1 { 76.0 } else { 24.0 }, 58.0), alles.max - vec2(if n > 1 { 76.0 } else { 24.0 }, 28.0));
            if let Some(t) = &bild {
                let gr = t.size_vec2();
                // Die kleine Fassung füllt schon den Platz des großen Bildes, bis es da ist.
                let f = (feld.width() / gr.x).min(feld.height() / gr.y).min(if gr.x < 700.0 { 3.0 } else { 1.5 });
                egui::Image::new(t).corner_radius(CornerRadius::same(6)).paint_at(ui, Rect::from_center_size(feld.center(), gr * f));
            } else if stand.is_some() {
                p.text(feld.center(), Align2::CENTER_CENTER, if self.s.englisch { "The image could not be loaded." } else { "Das Bild konnte nicht geladen werden." }, FontId::proportional(17.0), LEISE);
            }
            if stand.is_none() && self.listen.get(&id).is_some_and(|l| !l.is_empty()) {
                let c = if bild.is_some() { alles.center_top() + vec2(0.0, 30.0) } else { feld.center() };
                ui.put(Rect::from_center_size(c, Vec2::splat(30.0)), egui::Spinner::new().size(26.0));
            }
            let kopf = if n > 1 { format!("{titel}   {} / {n}", g.nr + 1) } else { titel };
            p.text(alles.min + vec2(24.0, 30.0), Align2::LEFT_CENTER, kopf, fett(18.0), Color32::WHITE);
            zu |= ui.put(Rect::from_center_size(alles.right_top() + vec2(-74.0, 30.0), vec2(108.0, 34.0)), egui::Button::new(if self.s.englisch { "Close" } else { "Schließen" })).clicked();
            if n > 1 {
                for (x, d) in [(alles.left() + 38.0, -1), (alles.right() - 38.0, 1)] {
                    let q = Rect::from_center_size(Pos2::new(x, feld.center().y), vec2(48.0, 64.0));
                    if ui.put(q, egui::Button::new("")).on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                        schritt = d;
                    }
                    let (c, k) = (q.center(), d as f32 * 6.0);
                    ui.painter().add(egui::Shape::line(vec![c + vec2(-k, -11.0), c + vec2(k, 0.0), c + vec2(-k, 11.0)], Stroke::new(3.0_f32, TEXT)));
                }
            }
            zu |= r.clicked();
        });
        ctx.input(|i| {
            zu |= i.key_pressed(Key::Escape);
            schritt += i.key_pressed(Key::ArrowRight) as i32 - i.key_pressed(Key::ArrowLeft) as i32;
        });
        if schritt != 0 && n > 1 {
            g.nr = (g.nr as i32 + schritt).rem_euclid(n as i32) as usize;
        }
        if zu {
            self.gross = None;
        }
    }
}

fn ohne_paketnr(v: &str) -> &str {
    let v = v.split_once(':').map_or(v, |x| x.1);
    v.split_once('-').map_or(v, |x| x.0)
}
/// Release-Texte von GitHub sind Markdown; hier reicht die lesbare Fassung.
fn klartext(m: &str) -> String {
    m.lines()
        .map(|l| {
            let l = l.trim_end().replace("**", "").replace('`', "");
            let k = l.trim_start();
            if let Some(r) = k.strip_prefix("- ").or(k.strip_prefix("* ")) {
                format!("• {r}")
            } else {
                k.trim_start_matches('#').trim_start().to_string()
            }
        })
        .collect::<Vec<_>>()
        .join("\n")
}
fn streifen(ui: &mut Ui, c: Color32, f: impl FnOnce(&mut Ui)) {
    let r = Frame::new().fill(KARTE).corner_radius(CornerRadius::same(10)).inner_margin(Margin { left: 18, right: 14, top: 10, bottom: 10 }).show(ui, |ui| {
        ui.set_width(ui.available_width());
        ui.spacing_mut().interact_size.y = 34.0;
        ui.horizontal(f);
    });
    let q = r.response.rect;
    ui.painter().circle_filled(Pos2::new(q.left() + 9.0, q.center().y), 3.5, c);
    ui.add_space(2.0);
}

impl eframe::App for Hub {
    fn update(&mut self, ctx: &Context, _: &mut eframe::Frame) {
        self.post(ctx);
        // Bleibt der Hub offen, sucht er alle sechs Stunden von selbst.
        if !self.prueft && self.s.geprueft > 0 && jetzt().saturating_sub(self.s.geprueft) > 6 * STUNDE && self.pruef_fehler.is_none() {
            self.pruefen();
        }
        ctx.request_repaint_after(Duration::from_secs(600));
        egui::SidePanel::left("seite").exact_width(212.0).resizable(false).show_separator_line(false).frame(Frame::new().fill(SEITE).inner_margin(Margin::same(14))).show(ctx, |ui| self.seite(ui));
        egui::CentralPanel::default().frame(Frame::new().fill(GRUND).inner_margin(Margin { left: 22, right: 10, top: 18, bottom: 0 })).show(ctx, |ui| {
            ui.scope(|ui| {
                ui.set_max_width(ui.available_width() - 12.0);
                self.kopf(ui);
            });
            let v: Vec<Programm> = self.progs.iter().filter(|p| self.zeigt(p)).cloned().collect();
            if v.is_empty() {
                ui.add_space(30.0);
                let t = if self.ansicht == Ansicht::Updates { self.t("Alle installierten Programme sind aktuell.", "All installed programs are up to date.") } else { self.t("Hier erscheint alles, was du installiert hast.", "Everything you have installed will appear here.") };
                ui.label(RichText::new(t).color(LEISE).size(17.0));
            }
            let schluessel = match self.ansicht { Ansicht::Alle => "alle", Ansicht::Installiert => "inst", Ansicht::Updates => "upd", Ansicht::Gruppe(g) => g };
            egui::ScrollArea::vertical().id_salt(schluessel).auto_shrink(false).show(ui, |ui| {
                ui.set_max_width((ui.available_width() - 12.0).min(2200.0));
                // Auf breiten Bildschirmen stehen zwei Karten nebeneinander.
                if ui.available_width() > 1250.0 {
                    for paar in v.chunks(2) {
                        ui.columns(2, |sp| {
                            for (ui, p) in sp.iter_mut().zip(paar) {
                                ui.push_id(&p.id, |ui| self.karte(ui, p));
                            }
                        });
                    }
                } else {
                    for p in &v {
                        ui.push_id(&p.id, |ui| self.karte(ui, p));
                    }
                }
                ui.add_space(14.0);
            });
        });
        self.dialoge(ctx);
        self.grossbild(ctx);
    }
}
