fn main() {
    #[cfg(windows)]
    {
        let mut res = winresource::WindowsResource::new();
        res.set_icon("icons/icon.ico");

        let version = env!("CARGO_PKG_VERSION");
        res.set("CompanyName", "Zuchito");
        res.set("ProductName", "Zuchito Client");
        res.set("FileDescription", "Zuchito Client");
        res.set("LegalCopyright", "© 2026 Zuchito");
        res.set("OriginalFilename", "zuchito_app.exe");
        res.set("InternalName", "zuchito_app");
        res.set("FileVersion", version);
        res.set("ProductVersion", version);

        res.compile()
            .expect("failed to embed Windows icon resource");
    }
}
