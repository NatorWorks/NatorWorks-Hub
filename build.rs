fn main() {
    println!("cargo:rerun-if-changed=packaging/hub.ico");
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows") {
        let mut r = winresource::WindowsResource::new();
        r.set_icon("packaging/hub.ico");
        r.set("ProductName", "NatorWorks Hub");
        r.set("FileDescription", "NatorWorks Hub");
        r.set("LegalCopyright", "© 2026 Sascha Pape");
        r.compile().expect("Windows-Ressourcen");
    }
}
