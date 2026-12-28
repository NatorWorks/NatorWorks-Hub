//! Programmliste, Versionsvergleich und Auswahl des passenden Pakets.
use serde::{Deserialize, Serialize};

pub const HUB_ID: &str = "hub";
pub const HUB_REPO: &str = "NatorWorks/NatorWorks-Hub";
const EINGEBAUT: &str = include_str!("../programme.json");

#[derive(Clone, Deserialize)]
pub struct Text {
    pub de: String,
    pub en: String,
}
#[derive(Clone, Deserialize)]
pub struct Programm {
    pub id: String,
    pub name: String,
    pub repo: String,
    pub gruppe: String,
    pub pakete: Vec<String>,
    pub kurz: Text,
    pub info: Text,
}
#[derive(Deserialize)]
struct Datei {
    programme: Vec<Programm>,
}

fn wort_ok(s: &str) -> bool {
    !s.is_empty() && s.len() < 80 && !s.starts_with(['-', '.']) && s.chars().all(|c| c.is_ascii_alphanumeric() || "-_.+".contains(c))
}

/// Liest eine Programmliste. Es werden nur Projekte des Kontos NatorWorks angenommen.
pub fn lesen(json: &str) -> Option<Vec<Programm>> {
    let d: Datei = serde_json::from_str(json).ok()?;
    let ok = |p: &Programm| {
        wort_ok(&p.id)
            && p.id != HUB_ID
            && p.repo.strip_prefix("NatorWorks/").is_some_and(wort_ok)
            && !p.name.trim().is_empty()
            && !p.pakete.is_empty()
            && p.pakete.iter().all(|x| wort_ok(x))
    };
    let mut ids = std::collections::HashSet::new();
    let v: Vec<_> = d.programme.into_iter().filter(|p| ok(p) && ids.insert(p.id.clone())).collect();
    (!v.is_empty()).then_some(v)
}
pub fn eingebaut() -> Vec<Programm> {
    lesen(EINGEBAUT).expect("eingebaute Programmliste")
}
pub fn hub() -> Programm {
    let t = || Text { de: String::new(), en: String::new() };
    Programm { id: HUB_ID.into(), name: "NatorWorks Hub".into(), repo: HUB_REPO.into(), gruppe: String::new(), pakete: vec!["natorworks-hub".into()], kurz: t(), info: t() }
}

#[derive(Clone, Serialize, Deserialize, Debug, PartialEq)]
pub struct Asset {
    pub name: String,
    pub url: String,
    pub size: u64,
    pub sha256: Option<String>,
}
#[derive(Clone, Serialize, Deserialize, Debug)]
pub struct Release {
    pub tag: String,
    pub notes: String,
    pub assets: Vec<Asset>,
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum System {
    Deb,
    Rpm,
    AndereLinux,
    Windows,
}
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Art {
    Deb,
    Rpm,
    AppImage,
    Windows,
}

/// Sucht aus den Release-Dateien das passende Paket. `distro` sind die Kennungen
/// des Systems in absteigender Nähe, z. B. ["linuxmint", "ubuntu", "debian"].
/// `portable` sucht unter Windows die Fassung ohne Installation statt des Setups.
pub fn passendes_paket(assets: &[Asset], sys: System, distro: &[String], portable: bool) -> Option<(Asset, Art)> {
    let mut best: Option<(i32, &Asset, Art)> = None;
    for a in assets {
        let n = a.name.to_lowercase();
        let art = if n.ends_with(".deb") {
            Art::Deb
        } else if n.ends_with(".rpm") && !n.ends_with(".src.rpm") {
            Art::Rpm
        } else if n.ends_with(".appimage") {
            Art::AppImage
        } else if n.ends_with(".exe") || n.ends_with(".msi") {
            Art::Windows
        } else {
            continue;
        };
        if ["arm64", "aarch64", "armhf", "armv7", "i386", "i686", "dbgsym", "debuginfo"].iter().any(|x| n.contains(x)) {
            continue;
        }
        let mut p = match (sys, art) {
            (System::Deb, Art::Deb) | (System::Rpm, Art::Rpm) | (System::Windows, Art::Windows) => 100,
            (System::Deb | System::Rpm | System::AndereLinux, Art::AppImage) => 50,
            _ => continue,
        };
        if art == Art::Windows {
            if n.contains("portable") != portable {
                continue;
            }
            if n.contains("setup") || n.contains("install") {
                p += 10;
            }
        }
        for (wort, id) in [("mint", "linuxmint"), ("ubuntu", "ubuntu"), ("debian", "debian"), ("fedora", "fedora"), ("suse", "opensuse")] {
            if n.contains(wort) {
                match distro.iter().position(|d| d.starts_with(id)) {
                    Some(i) => p += 20 - i as i32,
                    None => p -= 30,
                }
            }
        }
        if best.as_ref().is_none_or(|b| p > b.0) {
            best = Some((p, a, art));
        }
    }
    best.map(|(_, a, art)| (a.clone(), art))
}

/// Zahlen einer Versionsangabe: "v1.0.2-1" wird zu [1, 0, 2].
pub fn zahlen(v: &str) -> Vec<u64> {
    let v = v.split_once(':').map_or(v, |x| x.1);
    let Some(start) = v.find(|c: char| c.is_ascii_digit()) else { return vec![] };
    let v = &v[start..];
    let ende = v.find(|c: char| !c.is_ascii_digit() && c != '.').unwrap_or(v.len());
    let mut z: Vec<u64> = v[..ende].split('.').filter_map(|x| x.parse().ok()).collect();
    while z.last() == Some(&0) {
        z.pop();
    }
    z
}
pub fn hat_zahlen(v: &str) -> bool {
    v.chars().any(|c| c.is_ascii_digit())
}

/// Was sich der Hub zu einer eigenen Installation merkt.
#[derive(Clone, Serialize, Deserialize, Debug)]
pub struct Merker {
    pub tag: String,
    pub version: String,
    pub paket: String,
}

pub fn update_noetig(installiert: &str, tag: &str, m: Option<&Merker>) -> bool {
    if let Some(m) = m {
        if m.version == installiert && m.tag == tag {
            return false;
        }
    }
    hat_zahlen(tag) && hat_zahlen(installiert) && zahlen(tag) > zahlen(installiert)
}

/// Bildpfade aus einer README in ihrer Reihenfolge. Nur Dateien aus dem Projekt selbst,
/// keine Logos und keine Bilder, die im Namen die andere Sprache tragen.
pub fn readme_bilder(text: &str, en: bool) -> Vec<String> {
    let mut v: Vec<String> = vec![];
    let mut stellen: Vec<(usize, &str)> = vec![];
    for (i, _) in text.match_indices("![") {
        if let Some(p) = text[i..].find("](").map(|k| i + k + 2) {
            let r = &text[p..];
            let ende = if r.starts_with('<') { r.find('>') } else { r.find([')', ' ', '\n']) };
            stellen.extend(ende.map(|e| (i, r[..e].trim_start_matches('<'))));
        }
    }
    for (i, _) in text.match_indices("<img") {
        let tag = &text[i..i + text[i..].find('>').unwrap_or(0)];
        for q in ['"', '\''] {
            if let Some((_, r)) = tag.split_once(&format!("src={q}")) {
                stellen.extend(r.split_once(q).map(|x| (i, x.0)));
            }
        }
    }
    stellen.sort_by_key(|s| s.0);
    for (_, p) in stellen {
        let p = p.split(['?', '#']).next().unwrap_or("").trim_start_matches("./").trim_start_matches('/').replace(' ', "%20");
        let klein = p.to_lowercase();
        // Ziffern trennen mit, damit auch „icon256.png“ als Symbol erkannt wird.
        let worte: Vec<&str> = klein.split(|c: char| !c.is_alphabetic()).collect();
        let fremd: &[&str] = if en { &["de", "deutsch", "german"] } else { &["en", "englisch", "english"] };
        let bild = [".png", ".jpg", ".jpeg", ".webp"].iter().any(|e| klein.ends_with(e));
        if bild && !p.contains("://") && !p.contains("..") && !p.contains('\\') && !worte.iter().any(|w| fremd.contains(w) || ["logo", "icon", "symbol", "badge"].contains(w)) && !v.contains(&p) {
            v.push(p);
        }
    }
    v
}

#[cfg(test)]
mod tests {
    use super::*;
    fn a(n: &str) -> Asset {
        Asset { name: n.into(), url: String::new(), size: 1, sha256: None }
    }
    fn wahl(n: &[&str], s: System, d: &[&str]) -> Option<String> {
        let v: Vec<_> = n.iter().map(|x| a(x)).collect();
        let d: Vec<_> = d.iter().map(|x| x.to_string()).collect();
        passendes_paket(&v, s, &d, false).map(|x| x.0.name)
    }
    #[test]
    fn katalog() {
        assert_eq!(eingebaut().len(), 11);
        let boese = r#"{"programme":[{"id":"x","name":"X","repo":"Fremd/X","gruppe":"foto","pakete":["x"],"kurz":{"de":"","en":""},"info":{"de":"","en":""}}]}"#;
        assert!(lesen(boese).is_none());
        assert!(lesen(&boese.replace("Fremd/X", "NatorWorks/../X")).is_none());
        assert!(lesen(&boese.replace("Fremd/X", "NatorWorks/X")).is_some());
        assert!(lesen(&boese.replace("Fremd/X", "NatorWorks/X").replace("[\"x\"]", "[\"-x\"]")).is_none());
    }
    #[test]
    fn readme() {
        let t = "<img src=\"https://github.com/user-attachments/x.png\" />\n# <img src=\"a/logo.png\"> X ![Eins (1)](docs/1-de.jpg)\n| ![b](./bilder/de/2.png \"Titel\") | <img width='3' src='docs/3.PNG?raw=true'> |\n![e](docs/1-en.jpg) ![s](x.svg) <img src=\"icon256.png\"> ![l](logo_128x128.png) ![b](bilder/de/2.png) ![f](../../y.png) ![offen](";
        assert_eq!(readme_bilder(t, false), ["docs/1-de.jpg", "bilder/de/2.png", "docs/3.PNG"]);
        assert_eq!(readme_bilder(t, true), ["docs/3.PNG", "docs/1-en.jpg"]);
    }
    #[test]
    fn versionen() {
        assert!(update_noetig("1.0.0-1", "v1.0.1", None));
        assert!(update_noetig("1.9.0", "v1.10.0", None));
        assert!(!update_noetig("1.0.0-1", "v1.0", None));
        assert!(!update_noetig("2:1.2.0", "1.1", None));
        assert!(!update_noetig("1.0.0", "neueste", None));
        let m = Merker { tag: "v2".into(), version: "1.0".into(), paket: "x".into() };
        assert!(!update_noetig("1.0", "v2", Some(&m)));
        assert!(update_noetig("1.0", "v3", Some(&m)));
    }
    #[test]
    fn pakete() {
        let mint = ["linuxmint", "ubuntu", "debian"];
        let alle = ["x_1_arm64.deb", "x_1_debian12_amd64.deb", "x_1_ubuntu_amd64.deb", "x-1.fc43.x86_64.rpm", "x-1.src.rpm", "x-1.AppImage", "x-1-portable.exe", "x-1-setup.exe", "SHA256SUMS"];
        assert_eq!(wahl(&alle, System::Deb, &mint).unwrap(), "x_1_ubuntu_amd64.deb");
        assert_eq!(wahl(&alle, System::Deb, &["debian"]).unwrap(), "x_1_debian12_amd64.deb");
        assert_eq!(wahl(&alle, System::Rpm, &["fedora"]).unwrap(), "x-1.fc43.x86_64.rpm");
        assert_eq!(wahl(&alle, System::Windows, &[]).unwrap(), "x-1-setup.exe");
        assert_eq!(wahl(&alle, System::AndereLinux, &["arch"]).unwrap(), "x-1.AppImage");
        let win: Vec<Asset> = ["x-1-setup.exe", "x-portable.exe"].iter().map(|n| a(n)).collect();
        assert_eq!(passendes_paket(&win, System::Windows, &[], true).unwrap().0.name, "x-portable.exe");
        assert!(passendes_paket(&win[..1], System::Windows, &[], true).is_none());
        assert_eq!(wahl(&["x.deb"], System::Rpm, &["fedora"]), None);
        assert_eq!(wahl(&["x.deb"], System::Windows, &[]), None);
    }
}
