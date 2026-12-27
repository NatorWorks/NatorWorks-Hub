// NatorWorks Hub – installiert und aktualisiert alle Nator-Programme.
// © 2026 Sascha Pape. Lizenz: GPL-3.0-or-later
#![cfg_attr(windows, windows_subsystem = "windows")]
mod app;
mod katalog;
mod netz;
mod system;

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;

#[derive(Clone, Default)]
pub struct Abbruch(Arc<AtomicBool>);
impl Abbruch {
    pub fn ist(&self) -> bool {
        self.0.load(Ordering::Relaxed)
    }
    pub fn setzen(&self) {
        self.0.store(true, Ordering::Relaxed)
    }
}

pub fn symbol(id: &str) -> Option<&'static [u8]> {
    macro_rules! s { ($($n:literal),*) => { match id { $($n => Some(include_bytes!(concat!("../assets/icons/", $n, ".png")).as_slice()),)* _ => None } } }
    s!("alignator", "astronator", "hdrminator", "illuminator", "panoraminator", "rawinator", "retouchinator", "upscalinator", "gravinator", "plottinator", "hub", "cup")
}

/// Eingebaute kleine Vorschaubilder: So ist beim ersten Start sofort etwas zu sehen.
pub fn vorschau(id: &str, en: bool) -> Option<&'static [u8]> {
    macro_rules! v { ($($n:literal),*) => { match (id, en) { $(($n, false) => Some(include_bytes!(concat!("../assets/vorschau/de/", $n, ".jpg")).as_slice()), ($n, true) => Some(include_bytes!(concat!("../assets/vorschau/en/", $n, ".jpg")).as_slice()),)* _ => None } } }
    v!("alignator", "astronator", "hdrminator", "illuminator", "panoraminator", "rawinator", "retouchinator", "upscalinator", "gravinator", "plottinator")
}

fn main() {
    if std::env::args().any(|a| a == "--version") {
        println!("NatorWorks Hub {}", env!("CARGO_PKG_VERSION"));
        return;
    }
    system::aufraeumen();
    let icon = eframe::icon_data::from_png_bytes(symbol("hub").unwrap()).unwrap();
    let o = eframe::NativeOptions {
        viewport: eframe::egui::ViewportBuilder::default().with_title("NatorWorks Hub").with_app_id("natorworks-hub").with_inner_size([1160.0, 700.0]).with_min_inner_size([720.0, 480.0]).with_icon(icon),
        centered: true,
        ..Default::default()
    };
    if let Err(e) = eframe::run_native("natorworks-hub", o, Box::new(|cc| Ok(Box::new(app::Hub::neu(cc))))) {
        system::meldung(&format!("Der NatorWorks Hub konnte kein Fenster öffnen. Bitte den Grafiktreiber aktualisieren.\nNatorWorks Hub could not open a window. Please update your graphics driver.\n\n{e}"));
        std::process::exit(1);
    }
}
