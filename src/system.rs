//! Installieren, Entfernen, Starten und Erkennen der Programme.
use crate::katalog::{Art, Merker, Programm, System, HUB_ID};
use std::collections::HashMap;
use std::path::PathBuf;

#[derive(Clone, Debug)]
pub struct Installiert {
    pub version: String,
    /// Paketname, Pfad des AppImages oder Deinstallationsbefehl (Windows)
    pub paket: String,
    pub art: Art,
}
pub struct Auftrag {
    pub id: String,
    pub name: String,
    pub datei: PathBuf,
    pub art: Art,
    pub tag: String,
}
#[derive(Clone, Debug, PartialEq)]
pub enum SysFehler {
    /// Passwortabfrage bzw. Rückfrage von Windows abgelehnt
    Abgelehnt,
    KeinPkexec,
    Fehlgeschlagen(String),
}

pub use imp::*;

#[cfg(not(windows))]
mod imp {
    use super::*;
    use std::os::unix::fs::PermissionsExt;
    use std::process::{Command, Stdio};

    const HELFER: &str = "/usr/lib/natorworks-hub/hub-helper";
    const HELFER_TEXT: &str = include_str!("helper.sh");

    fn home() -> PathBuf {
        std::env::var_os("HOME").map(PathBuf::from).unwrap_or_else(|| "/tmp".into())
    }
    fn xdg(var: &str, ersatz: &str) -> PathBuf {
        std::env::var_os(var).map(PathBuf::from).filter(|p| p.is_absolute()).unwrap_or_else(|| home().join(ersatz))
    }
    pub fn daten() -> PathBuf {
        xdg("XDG_DATA_HOME", ".local/share").join("natorworks-hub")
    }
    pub fn cache() -> PathBuf {
        xdg("XDG_CACHE_HOME", ".cache").join("natorworks-hub")
    }

    pub fn erkennen() -> (System, Vec<String>) {
        let t = std::fs::read_to_string("/etc/os-release").unwrap_or_default();
        let feld = |k: &str| t.lines().find_map(|l| l.strip_prefix(k)?.strip_prefix('=').map(|v| v.trim_matches(['"', '\'']).to_lowercase())).unwrap_or_default();
        let mut d = vec![feld("ID")];
        d.extend(feld("ID_LIKE").split_whitespace().map(String::from));
        let da = |p: &str| std::path::Path::new(p).exists();
        let s = if da("/run/ostree-booted") {
            System::AndereLinux
        } else if da("/usr/bin/apt-get") && da("/usr/bin/dpkg-query") && !d.iter().any(|x| x == "fedora") {
            System::Deb
        } else if da("/usr/bin/rpm") && (da("/usr/bin/dnf") || da("/usr/bin/zypper")) {
            System::Rpm
        } else {
            System::AndereLinux
        };
        (s, d)
    }

    fn ausgabe(c: &str, args: &[&str]) -> String {
        Command::new(c).args(args).env("LC_ALL", "C").stderr(Stdio::null()).stdin(Stdio::null()).output().map(|o| String::from_utf8_lossy(&o.stdout).into_owned()).unwrap_or_default()
    }

    pub fn installiert(progs: &[Programm], merker: &HashMap<String, Merker>, sys: System) -> HashMap<String, Installiert> {
        let namen = |p: &Programm| {
            let mut v = p.pakete.clone();
            if let Some(m) = merker.get(&p.id) {
                v.insert(0, m.paket.clone());
            }
            v.retain(|x| !x.starts_with(['/', '-']));
            v
        };
        let alle: Vec<String> = progs.iter().flat_map(&namen).collect();
        let mut args: Vec<&str> = match sys {
            System::Deb => vec!["-W", "-f", "${Package}\t${Version}\t${db:Status-Status}\n"],
            _ => vec!["-q", "--qf", "%{NAME}\t%{VERSION}-%{RELEASE}\tinstalled\n"],
        };
        args.extend(alle.iter().map(String::as_str));
        let t = match sys {
            System::Deb => ausgabe("dpkg-query", &args),
            System::Rpm => ausgabe("rpm", &args),
            _ => String::new(),
        };
        let mut da: HashMap<&str, &str> = HashMap::new();
        for z in t.lines() {
            if let [n, v, "installed"] = z.split('\t').collect::<Vec<_>>()[..] {
                da.insert(n, v);
            }
        }
        let mut erg = HashMap::new();
        for p in progs {
            let art = if sys == System::Deb { Art::Deb } else { Art::Rpm };
            if let Some(n) = namen(p).iter().find(|n| da.contains_key(n.as_str())) {
                erg.insert(p.id.clone(), Installiert { version: da[n.as_str()].into(), paket: n.clone(), art });
            } else if let Some(m) = merker.get(&p.id).filter(|m| m.paket.starts_with('/') && std::path::Path::new(&m.paket).exists()) {
                erg.insert(p.id.clone(), Installiert { version: m.version.clone(), paket: m.paket.clone(), art: Art::AppImage });
            }
        }
        erg
    }

    /// Ein Aufruf für alle Pakete, damit das Passwort nur einmal nötig ist.
    fn helfer(aktion: &str, dinge: &[String]) -> Vec<Result<(), SysFehler>> {
        let mut c = Command::new("pkexec");
        if std::path::Path::new(HELFER).exists() {
            c.arg(HELFER);
        } else {
            c.args(["/bin/sh", "-c", HELFER_TEXT, "hub-helper"]);
        }
        c.arg(aktion).args(dinge).stdin(Stdio::null());
        let o = match c.output() {
            Ok(o) => o,
            Err(_) => return vec![Err(SysFehler::KeinPkexec); dinge.len()],
        };
        let t = String::from_utf8_lossy(&o.stdout);
        let _ = std::fs::create_dir_all(cache());
        let _ = std::fs::write(cache().join("letzte-installation.log"), format!("{aktion} {dinge:?}\n{t}\n{}", String::from_utf8_lossy(&o.stderr)));
        if !t.contains("NWHUB ") && matches!(o.status.code(), Some(126 | 127)) {
            return vec![Err(SysFehler::Abgelehnt); dinge.len()];
        }
        let mut erg = vec![Err(SysFehler::Fehlgeschlagen(String::new())); dinge.len()];
        let (mut i, mut letzte) = (0, String::new());
        for z in t.lines() {
            if z.starts_with("NWHUB ") {
                if i < erg.len() {
                    erg[i] = if z.starts_with("NWHUB OK") { Ok(()) } else { Err(SysFehler::Fehlgeschlagen(std::mem::take(&mut letzte))) };
                }
                letzte.clear();
                i += 1;
            } else if letzte.contains("Depends:") {
                // Die fehlende Abhängigkeit sagt mehr als die allgemeine Fehlerzeile danach.
            } else if !z.contains("Depends:") && (z.starts_with("E: ") || z.to_lowercase().starts_with("error") || z.contains("nothing provides")) {
                letzte = z.trim().to_string();
            } else if z.contains("Depends:") {
                letzte = z.trim().to_string();
            }
        }
        erg
    }

    pub fn installieren(auf: &[Auftrag]) -> Vec<Result<Merker, SysFehler>> {
        let mut erg: Vec<Result<Merker, SysFehler>> = auf.iter().map(|_| Err(SysFehler::Fehlgeschlagen(String::new()))).collect();
        for (art, aktion) in [(Art::Deb, "install-deb"), (Art::Rpm, "install-rpm")] {
            let idx: Vec<usize> = (0..auf.len()).filter(|&i| auf[i].art == art).collect();
            if idx.is_empty() {
                continue;
            }
            let pfade: Vec<String> = idx.iter().map(|&i| auf[i].datei.to_string_lossy().into_owned()).collect();
            for (k, r) in helfer(aktion, &pfade).into_iter().enumerate() {
                let i = idx[k];
                erg[i] = r.map(|_| {
                    let t = if art == Art::Deb {
                        ausgabe("dpkg-deb", &["-W", "--showformat", "${Package}\t${Version}", &pfade[k]])
                    } else {
                        ausgabe("rpm", &["-qp", "--qf", "%{NAME}\t%{VERSION}-%{RELEASE}", &pfade[k]])
                    };
                    let (p, v) = t.trim().split_once('\t').unwrap_or((&auf[i].id, &auf[i].tag));
                    Merker { tag: auf[i].tag.clone(), version: v.into(), paket: p.into() }
                });
            }
        }
        for (i, a) in auf.iter().enumerate().filter(|(_, a)| a.art == Art::AppImage) {
            erg[i] = appimage(a).map_err(|e| SysFehler::Fehlgeschlagen(e.to_string()));
        }
        erg
    }

    fn appimage(a: &Auftrag) -> std::io::Result<Merker> {
        let eigen = std::env::var_os("APPIMAGE").filter(|_| a.id == HUB_ID).map(PathBuf::from);
        let ziel = eigen.clone().unwrap_or_else(|| daten().join("programme").join(format!("{}.AppImage", a.id)));
        std::fs::create_dir_all(ziel.parent().unwrap())?;
        let neu_installiert = !ziel.exists();
        // Erst daneben ablegen, dann umbenennen: So bleibt ein laufendes Programm heil.
        let neu = ziel.with_extension("neu");
        std::fs::copy(&a.datei, &neu)?;
        std::fs::set_permissions(&neu, std::fs::Permissions::from_mode(0o755))?;
        std::fs::rename(&neu, &ziel)?;
        if eigen.is_none() {
            let icon = daten().join("programme").join(format!("{}.png", a.id));
            if let Some(b) = crate::symbol(&a.id) {
                std::fs::write(&icon, b)?;
            }
            let d = starter(&a.id);
            std::fs::create_dir_all(d.parent().unwrap())?;
            let name: String = a.name.chars().filter(|c| !c.is_control()).collect();
            std::fs::write(&d, format!("[Desktop Entry]\nType=Application\nName={name}\nExec=\"{}\" %F\nIcon={}\nCategories=Graphics;\n", ziel.display(), icon.display()))?;
            if let Some(s) = schreibtisch(&a.id).filter(|s| neu_installiert && !s.exists()) {
                if std::fs::copy(&d, &s).is_ok() {
                    let _ = std::fs::set_permissions(&s, std::fs::Permissions::from_mode(0o755));
                    ausgabe("gio", &["set", &s.to_string_lossy(), "metadata::trusted", "true"]);
                }
            }
        }
        Ok(Merker { tag: a.tag.clone(), version: a.tag.trim_start_matches(['v', 'V']).into(), paket: ziel.to_string_lossy().into() })
    }
    fn schreibtisch(id: &str) -> Option<PathBuf> {
        let d = PathBuf::from(ausgabe("xdg-user-dir", &["DESKTOP"]).trim());
        (d.is_absolute() && d != home() && d.is_dir()).then(|| d.join(format!("natorworks-{id}.desktop")))
    }
    fn starter(id: &str) -> PathBuf {
        xdg("XDG_DATA_HOME", ".local/share").join("applications").join(format!("natorworks-{id}.desktop"))
    }

    pub fn entfernen(id: &str, _name: &str, i: &Installiert) -> Result<(), SysFehler> {
        match i.art {
            Art::Deb => helfer("remove-deb", &[i.paket.clone()]).remove(0),
            Art::Rpm => helfer("remove-rpm", &[i.paket.clone()]).remove(0),
            _ => {
                std::fs::remove_file(&i.paket).map_err(|e| SysFehler::Fehlgeschlagen(e.to_string()))?;
                let _ = std::fs::remove_file(starter(id));
                if let Some(s) = schreibtisch(id) {
                    let _ = std::fs::remove_file(s);
                }
                let _ = std::fs::remove_file(daten().join("programme").join(format!("{id}.png")));
                Ok(())
            }
        }
    }

    /// Zerlegt eine Exec-Zeile nach der Desktop-Entry-Regel und lässt Platzhalter wie %F weg.
    pub fn exec_teile(z: &str) -> Vec<String> {
        let (mut v, mut w, mut quote, mut offen) = (vec![], String::new(), false, false);
        let mut it = z.chars();
        while let Some(c) = it.next() {
            match c {
                '"' => {
                    quote = !quote;
                    offen = true;
                }
                '\\' if quote => w.extend(it.next()),
                '%' => {
                    if it.next() == Some('%') {
                        w.push('%')
                    }
                }
                c if c.is_whitespace() && !quote => {
                    if offen || !w.is_empty() {
                        v.push(std::mem::take(&mut w));
                    }
                    offen = false;
                }
                c => w.push(c),
            }
        }
        if offen || !w.is_empty() {
            v.push(w);
        }
        v
    }

    fn los(teile: &[String]) -> Result<(), SysFehler> {
        use std::os::unix::process::CommandExt;
        let (p, a) = teile.split_first().ok_or(SysFehler::Fehlgeschlagen(String::new()))?;
        let mut c = Command::new(p);
        c.args(a).current_dir(home()).stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null()).process_group(0);
        for v in ["APPDIR", "APPIMAGE", "ARGV0", "OWD"] {
            c.env_remove(v);
        }
        let mut k = c.spawn().map_err(|e| SysFehler::Fehlgeschlagen(e.to_string()))?;
        std::thread::spawn(move || k.wait());
        Ok(())
    }

    pub fn starten(id: &str, _name: &str, i: &Installiert) -> Result<(), SysFehler> {
        let liste = match i.art {
            Art::Deb => ausgabe("dpkg-query", &["-L", &i.paket]),
            Art::Rpm => ausgabe("rpm", &["-ql", &i.paket]),
            _ => return los(&[i.paket.clone()]),
        };
        for d in liste.lines().filter(|l| l.contains("/applications/") && l.ends_with(".desktop")) {
            let t = std::fs::read_to_string(d).unwrap_or_default();
            let haupt = t.split("\n[").next().unwrap_or("");
            if haupt.lines().any(|l| l.trim() == "NoDisplay=true") {
                continue;
            }
            if let Some(e) = haupt.lines().find_map(|l| l.strip_prefix("Exec=")) {
                return los(&exec_teile(e));
            }
        }
        match liste.lines().find(|l| l.starts_with("/usr/bin/") && l.contains(id)) {
            Some(b) => los(&[b.to_string()]),
            None => Err(SysFehler::Fehlgeschlagen(String::new())),
        }
    }

    pub fn portabel() -> bool {
        false
    }
    pub fn aufraeumen() {}
    pub fn oeffnen(url: &str) {
        let _ = los(&["xdg-open".into(), url.into()]);
    }
    pub fn neustart() {
        let p = std::env::var("APPIMAGE").unwrap_or_else(|_| {
            // Nach einem Update zeigt /proc auf „… (deleted)“, der Pfad selbst stimmt weiter.
            std::env::current_exe().map(|p| p.to_string_lossy().trim_end_matches(" (deleted)").to_string()).unwrap_or_else(|_| "natorworks-hub".into())
        });
        let _ = los(&[p]);
    }
    pub fn meldung(t: &str) {
        eprintln!("{t}");
        let _ = Command::new("notify-send").args(["NatorWorks Hub", t]).status();
    }

    #[test]
    fn exec() {
        assert_eq!(exec_teile("rawinator %F"), ["rawinator"]);
        assert_eq!(exec_teile("\"/opt/a b/x\" --n=\"1 2\" %u"), ["/opt/a b/x", "--n=1 2"]);
        assert_eq!(exec_teile("env A=1 x 50%%"), ["env", "A=1", "x", "50%"]);
    }
}

#[cfg(windows)]
mod imp {
    use super::*;
    use std::path::Path;
    use std::time::{Duration, Instant};
    use windows_sys::Win32::Foundation::{CloseHandle, GetLastError, ERROR_CANCELLED};
    use windows_sys::Win32::System::Com::{CoInitializeEx, COINIT_APARTMENTTHREADED};
    use windows_sys::Win32::System::Threading::{GetExitCodeProcess, WaitForSingleObject, INFINITE};
    use windows_sys::Win32::UI::Shell::{ShellExecuteExW, SEE_MASK_NOASYNC, SEE_MASK_NOCLOSEPROCESS, SHELLEXECUTEINFOW};
    use windows_sys::Win32::UI::WindowsAndMessaging::{MessageBoxW, MB_ICONERROR, SW_SHOWNORMAL};
    use winreg::enums::*;
    use winreg::RegKey;

    fn w(s: &str) -> Vec<u16> {
        s.encode_utf16().chain([0]).collect()
    }
    fn lokal() -> PathBuf {
        std::env::var_os("LOCALAPPDATA").map(PathBuf::from).unwrap_or_else(std::env::temp_dir).join("NatorWorks Hub")
    }
    pub fn daten() -> PathBuf {
        lokal().join("daten")
    }
    pub fn cache() -> PathBuf {
        lokal().join("cache")
    }
    pub fn erkennen() -> (System, Vec<String>) {
        (System::Windows, vec![])
    }

    fn shell(datei: &str, args: &str, warten: bool) -> Result<u32, SysFehler> {
        let (f, a) = (w(datei), w(args));
        unsafe {
            CoInitializeEx(std::ptr::null(), COINIT_APARTMENTTHREADED as u32);
            let mut i: SHELLEXECUTEINFOW = std::mem::zeroed();
            i.cbSize = std::mem::size_of::<SHELLEXECUTEINFOW>() as u32;
            i.fMask = SEE_MASK_NOASYNC | SEE_MASK_NOCLOSEPROCESS;
            i.lpFile = f.as_ptr();
            i.lpParameters = a.as_ptr();
            i.nShow = SW_SHOWNORMAL;
            if ShellExecuteExW(&mut i) == 0 {
                let e = GetLastError();
                return Err(if e == ERROR_CANCELLED { SysFehler::Abgelehnt } else { SysFehler::Fehlgeschlagen(format!("Windows {e}")) });
            }
            let mut code = 0;
            if !i.hProcess.is_null() {
                if warten {
                    WaitForSingleObject(i.hProcess, INFINITE);
                    GetExitCodeProcess(i.hProcess, &mut code);
                }
                CloseHandle(i.hProcess);
            }
            Ok(code)
        }
    }

    struct Eintrag {
        name: String,
        version: String,
        weg: String,
        ordner: String,
    }
    fn eintraege() -> Vec<Eintrag> {
        let mut v = vec![];
        for (h, f) in [(HKEY_CURRENT_USER, 0), (HKEY_LOCAL_MACHINE, KEY_WOW64_64KEY), (HKEY_LOCAL_MACHINE, KEY_WOW64_32KEY)] {
            let Ok(k) = RegKey::predef(h).open_subkey_with_flags("Software\\Microsoft\\Windows\\CurrentVersion\\Uninstall", KEY_READ | f) else { continue };
            for n in k.enum_keys().flatten() {
                let Ok(s) = k.open_subkey_with_flags(&n, KEY_READ | f) else { continue };
                let g = |x: &str| s.get_value::<String, _>(x).unwrap_or_default();
                v.push(Eintrag { name: g("DisplayName"), version: g("DisplayVersion"), weg: g("UninstallString"), ordner: g("InstallLocation").trim_matches('"').into() });
            }
        }
        v
    }
    /// „Rawinator“, „Rawinator 1.0“ und „Rawinator (64-Bit)“ passen, „Rawinatoren“ nicht.
    pub fn name_passt(eintrag: &str, name: &str) -> bool {
        eintrag.to_lowercase().strip_prefix(&name.to_lowercase()).is_some_and(|r| !r.starts_with(char::is_alphanumeric))
    }

    pub fn installiert(progs: &[Programm], merker: &HashMap<String, Merker>, _s: System) -> HashMap<String, Installiert> {
        let e = eintraege();
        progs
            .iter()
            .filter_map(|p| {
                let x = e.iter().find(|x| name_passt(&x.name, &p.name))?;
                let version = if x.version.is_empty() { merker.get(&p.id).map(|m| m.version.clone()).unwrap_or_else(|| "?".into()) } else { x.version.clone() };
                Some((p.id.clone(), Installiert { version, paket: x.weg.clone(), art: Art::Windows }))
            })
            .collect()
    }

    /// Erkennt gängige Setup-Bauarten, damit das Setup ohne Durchklicken läuft.
    fn stille_schalter(p: &Path) -> &'static str {
        use std::io::Read;
        let mut b = vec![];
        if let Ok(f) = std::fs::File::open(p) {
            let _ = f.take(2 << 20).read_to_end(&mut b);
        }
        let hat = |s: &[u8]| b.windows(s.len()).any(|x| x == s);
        if hat(b"Nullsoft.NSIS") {
            "/S"
        } else if hat(b"JR.Inno.Setup") {
            "/SILENT /SUPPRESSMSGBOXES /NORESTART"
        } else {
            ""
        }
    }

    pub fn installieren(auf: &[Auftrag]) -> Vec<Result<Merker, SysFehler>> {
        auf.iter()
            .map(|a| {
                let d = a.datei.to_string_lossy().into_owned();
                let schalter = stille_schalter(&a.datei);
                if a.id == HUB_ID && portabel() {
                    ersetzen(&a.datei).map_err(|e| SysFehler::Fehlgeschlagen(e.to_string()))?;
                    return Ok(Merker { tag: a.tag.clone(), version: String::new(), paket: String::new() });
                }
                if a.id == HUB_ID {
                    // Das Setup wartet, bis der Hub beendet ist, und startet ihn danach neu.
                    shell(&d, "/S /NEUSTART", false)?;
                    return Ok(Merker { tag: a.tag.clone(), version: String::new(), paket: String::new() });
                }
                let code = if d.to_lowercase().ends_with(".msi") { shell("msiexec.exe", &format!("/i \"{d}\" /passive /norestart"), true)? } else { shell(&d, schalter, true)? };
                if code != 0 && code != 3010 {
                    return Err(SysFehler::Fehlgeschlagen(format!("Setup-Code {code}")));
                }
                let version = eintraege().into_iter().find(|x| name_passt(&x.name, &a.name)).map(|x| x.version).filter(|v| !v.is_empty());
                Ok(Merker { tag: a.tag.clone(), version: version.unwrap_or_else(|| a.tag.trim_start_matches(['v', 'V']).into()), paket: a.id.clone() })
            })
            .collect()
    }

    pub fn entfernen(_id: &str, name: &str, i: &Installiert) -> Result<(), SysFehler> {
        let s = i.paket.trim();
        let (exe, args) = if let Some(r) = s.strip_prefix('"') {
            r.split_once('"').unwrap_or((r, ""))
        } else if let Some(p) = s.to_lowercase().find(".exe") {
            s.split_at(p + 4)
        } else {
            (s, "")
        };
        let args = if exe.to_lowercase().contains("msiexec") { args.replace("/I", "/X") } else { args.to_string() };
        shell(exe, args.trim(), true)?;
        // Viele Deinstallationsprogramme laufen als Kopie weiter: warten, bis der Eintrag weg ist.
        let start = Instant::now();
        while start.elapsed() < Duration::from_secs(120) {
            if !eintraege().iter().any(|x| name_passt(&x.name, name)) {
                return Ok(());
            }
            std::thread::sleep(Duration::from_millis(500));
        }
        Err(SysFehler::Abgelehnt)
    }

    fn suche(ordner: &Path, tiefe: u32, passt: &dyn Fn(&str) -> bool) -> Option<PathBuf> {
        let mut unter = vec![];
        for e in std::fs::read_dir(ordner).ok()?.flatten() {
            let p = e.path();
            if p.is_dir() {
                unter.push(p);
            } else if passt(&e.file_name().to_string_lossy().to_lowercase()) {
                return Some(p);
            }
        }
        if tiefe == 0 {
            return None;
        }
        unter.iter().find_map(|u| suche(u, tiefe - 1, passt))
    }

    pub fn starten(id: &str, name: &str, _i: &Installiert) -> Result<(), SysFehler> {
        let (id, n) = (id.to_lowercase(), name.to_lowercase());
        let weg = |d: &str| d.contains("uninst") || d.contains("deinst") || d.contains("entfernen") || d.contains("unins0");
        for v in ["APPDATA", "ProgramData"] {
            let Some(b) = std::env::var_os(v) else { continue };
            let m = PathBuf::from(b).join("Microsoft\\Windows\\Start Menu\\Programs");
            if let Some(p) = suche(&m, 2, &|d| d.ends_with(".lnk") && d.starts_with(&n) && !weg(d)) {
                return shell(&p.to_string_lossy(), "", false).map(|_| ());
            }
        }
        for e in eintraege().iter().filter(|e| name_passt(&e.name, name) && !e.ordner.is_empty()) {
            if let Some(p) = suche(Path::new(&e.ordner), 1, &|d| d.ends_with(".exe") && d.starts_with(&id) && !weg(d)) {
                return shell(&p.to_string_lossy(), "", false).map(|_| ());
            }
        }
        Err(SysFehler::Fehlgeschlagen(String::new()))
    }

    pub fn oeffnen(url: &str) {
        let _ = shell(url, "", false);
    }
    pub fn neustart() {}
    /// Läuft der Hub ohne Installation? Neben dem installierten Hub liegt sein Deinstallationsprogramm.
    pub fn portabel() -> bool {
        std::env::current_exe().is_ok_and(|p| !p.with_file_name("Uninstall.exe").exists())
    }
    fn daneben(p: &Path, endung: &str) -> PathBuf {
        let mut s = p.as_os_str().to_owned();
        s.push(endung);
        s.into()
    }
    /// Tauscht die laufende Datei aus und startet die neue. Windows erlaubt das Umbenennen, nicht das Überschreiben.
    fn ersetzen(neu: &Path) -> std::io::Result<()> {
        let ich = std::env::current_exe()?;
        let (kopie, alt) = (daneben(&ich, ".neu"), daneben(&ich, ".alt"));
        std::fs::copy(neu, &kopie)?;
        let _ = std::fs::remove_file(&alt);
        std::fs::rename(&ich, &alt)?;
        if let Err(e) = std::fs::rename(&kopie, &ich) {
            let _ = std::fs::rename(&alt, &ich);
            return Err(e);
        }
        std::process::Command::new(&ich).spawn().map(|_| ())
    }
    /// Entfernt nach einem Update die alte Datei, sobald der alte Hub beendet ist.
    pub fn aufraeumen() {
        let Ok(ich) = std::env::current_exe() else { return };
        let alt = daneben(&ich, ".alt");
        if alt.exists() {
            std::thread::spawn(move || {
                for _ in 0..40 {
                    if std::fs::remove_file(&alt).is_ok() {
                        break;
                    }
                    std::thread::sleep(Duration::from_millis(500));
                }
            });
        }
    }
    pub fn meldung(t: &str) {
        unsafe {
            MessageBoxW(std::ptr::null_mut(), w(t).as_ptr(), w("NatorWorks Hub").as_ptr(), MB_ICONERROR);
        }
    }
}
