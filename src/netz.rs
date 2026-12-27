//! Alles, was über das Internet geht. Verbindungen gehen nur zu GitHub.
use crate::katalog::{Asset, Release};
use crate::Abbruch;
use sha2::{Digest, Sha256};
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::sync::mpsc;
use std::time::Duration;
use ureq::tls::{RootCerts, TlsConfig};

#[derive(Clone, Debug, PartialEq)]
pub enum Fehler {
    KeineVerbindung,
    Limit,
    Http(u16),
    Pruefsumme,
    OhnePruefsumme,
    Abgebrochen,
    Datei(String),
    Ungueltig,
}

struct Basis {
    api: String,
    raw: String,
    dl: String,
}
fn basis() -> Basis {
    #[cfg(feature = "testserver")]
    if let Ok(b) = std::env::var("NWHUB_TEST") {
        return Basis { api: format!("{b}/api"), raw: format!("{b}/raw"), dl: b };
    }
    Basis { api: "https://api.github.com".into(), raw: "https://raw.githubusercontent.com".into(), dl: "https://github.com".into() }
}

fn agent(body: Duration) -> ureq::Agent {
    ureq::Agent::config_builder()
        .https_only(!cfg!(feature = "testserver"))
        .user_agent(concat!("NatorWorks-Hub/", env!("CARGO_PKG_VERSION")))
        .timeout_connect(Some(Duration::from_secs(15)))
        .timeout_recv_response(Some(Duration::from_secs(30)))
        .timeout_recv_body(Some(body))
        .http_status_as_error(false)
        .max_idle_connections_per_host(12)
        .tls_config(TlsConfig::builder().root_certs(RootCerts::PlatformVerifier).build())
        .build()
        .into()
}

fn holen(url: &str, max: u64) -> Result<Vec<u8>, Fehler> {
    static VERBINDUNG: std::sync::OnceLock<ureq::Agent> = std::sync::OnceLock::new();
    let mut r = VERBINDUNG.get_or_init(|| agent(Duration::from_secs(60))).get(url).call().map_err(|_| Fehler::KeineVerbindung)?;
    let s = r.status().as_u16();
    if s == 429 || (s == 403 && r.headers().get("x-ratelimit-remaining").is_some_and(|v| v == "0")) {
        return Err(Fehler::Limit);
    }
    if s != 200 {
        return Err(Fehler::Http(s));
    }
    r.body_mut().with_config().limit(max).read_to_vec().map_err(|_| Fehler::KeineVerbindung)
}

/// Datei aus dem Hauptzweig eines Projekts, z. B. ein Screenshot.
pub fn projektdatei(repo: &str, pfad: &str, max: u64) -> Result<Vec<u8>, Fehler> {
    holen(&format!("{}/{repo}/HEAD/{pfad}", basis().raw), max)
}

/// Neuestes Release. `Ok(None)`: Projekt oder Release gibt es noch nicht.
pub fn release(repo: &str) -> Result<Option<Release>, Fehler> {
    #[derive(serde::Deserialize)]
    struct A {
        name: String,
        browser_download_url: String,
        size: u64,
        #[serde(default)]
        digest: Option<String>,
    }
    #[derive(serde::Deserialize)]
    struct R {
        tag_name: String,
        #[serde(default)]
        body: Option<String>,
        assets: Vec<A>,
    }
    let b = basis();
    let roh = match holen(&format!("{}/repos/{repo}/releases/latest", b.api), 8 << 20) {
        Err(Fehler::Http(404)) => return Ok(None),
        x => x?,
    };
    let r: R = serde_json::from_slice(&roh).map_err(|_| Fehler::Ungueltig)?;
    let erlaubt = format!("{}/{repo}/releases/download/", b.dl).to_lowercase();
    let mut assets: Vec<Asset> = r
        .assets
        .into_iter()
        .filter(|a| a.browser_download_url.to_lowercase().starts_with(&erlaubt))
        .map(|a| Asset { name: a.name, url: a.browser_download_url, size: a.size, sha256: a.digest.and_then(|d| hash_ok(d.strip_prefix("sha256:")?)) })
        .collect();
    // Falls GitHub keine Prüfsumme nennt, hilft eine Datei SHA256SUMS im Release.
    if assets.iter().any(|a| a.sha256.is_none()) {
        if let Some(s) = assets.iter().find(|a| a.name.to_uppercase().starts_with("SHA256SUMS")).cloned() {
            if let Ok(t) = holen(&s.url, 1 << 20) {
                for z in String::from_utf8_lossy(&t).lines() {
                    if let Some((h, n)) = z.split_once(char::is_whitespace) {
                        let n = n.trim().trim_start_matches(['*', '.', '/']);
                        for a in assets.iter_mut().filter(|a| a.name == n && a.sha256.is_none()) {
                            a.sha256 = hash_ok(h);
                        }
                    }
                }
            }
        }
    }
    Ok(Some(Release { tag: r.tag_name, notes: r.body.unwrap_or_default(), assets }))
}
fn hash_ok(h: &str) -> Option<String> {
    (h.len() == 64 && h.chars().all(|c| c.is_ascii_hexdigit())).then(|| h.to_lowercase())
}

/// Lädt ein Paket und prüft Größe und SHA-256. Erst danach bekommt die Datei ihren Namen.
pub fn laden(a: &Asset, ordner: &Path, ab: &Abbruch, mut fortschritt: impl FnMut(u64)) -> Result<PathBuf, Fehler> {
    let soll = a.sha256.clone().ok_or(Fehler::OhnePruefsumme)?;
    let dat = |e: std::io::Error| Fehler::Datei(e.to_string());
    std::fs::create_dir_all(ordner).map_err(dat)?;
    let name: String = a.name.chars().map(|c| if c.is_ascii_alphanumeric() || "._+-~".contains(c) { c } else { '_' }).collect();
    let ziel = ordner.join(name.trim_start_matches(['.', '-']));
    let teil = ordner.join(format!("{}.teil", name.trim_start_matches(['.', '-'])));

    // Eigener Lesefaden: So greifen „Abbrechen“ und die Wartezeit auch bei hängender Leitung.
    let (tx, rx) = mpsc::sync_channel::<Result<Vec<u8>, Fehler>>(8);
    let url = a.url.clone();
    std::thread::spawn(move || {
        let mut r = match agent(Duration::from_secs(6 * 3600)).get(&url).call() {
            Ok(r) if r.status() == 200 => r,
            Ok(r) => return drop(tx.send(Err(Fehler::Http(r.status().as_u16())))),
            Err(_) => return drop(tx.send(Err(Fehler::KeineVerbindung))),
        };
        let mut l = r.body_mut().as_reader();
        loop {
            let mut p = vec![0u8; 256 << 10];
            match l.read(&mut p) {
                Ok(0) => return,
                Ok(n) => {
                    p.truncate(n);
                    if tx.send(Ok(p)).is_err() {
                        return;
                    }
                }
                Err(_) => return drop(tx.send(Err(Fehler::KeineVerbindung))),
            }
        }
    });
    let mut lauf = || -> Result<(), Fehler> {
        let mut f = std::fs::File::create(&teil).map_err(dat)?;
        let (mut h, mut n, mut still) = (Sha256::new(), 0u64, 0);
        loop {
            if ab.ist() {
                return Err(Fehler::Abgebrochen);
            }
            match rx.recv_timeout(Duration::from_millis(250)) {
                Ok(p) => {
                    let p = p?;
                    still = 0;
                    n += p.len() as u64;
                    if n > a.size {
                        return Err(Fehler::Pruefsumme);
                    }
                    h.update(&p);
                    f.write_all(&p).map_err(dat)?;
                    fortschritt(n);
                }
                Err(mpsc::RecvTimeoutError::Timeout) => {
                    still += 1;
                    if still > 240 {
                        return Err(Fehler::KeineVerbindung);
                    }
                }
                Err(mpsc::RecvTimeoutError::Disconnected) => break,
            }
        }
        f.sync_all().map_err(dat)?;
        let ist: String = h.finalize().iter().map(|b| format!("{b:02x}")).collect();
        if n < a.size {
            return Err(Fehler::KeineVerbindung);
        }
        if ist != soll {
            return Err(Fehler::Pruefsumme);
        }
        Ok(())
    };
    match lauf() {
        Ok(()) => {
            std::fs::rename(&teil, &ziel).map_err(dat)?;
            Ok(ziel)
        }
        Err(e) => {
            let _ = std::fs::remove_file(&teil);
            Err(e)
        }
    }
}
