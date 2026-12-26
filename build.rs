fn main() {
    #[cfg(windows)]
    {
        let icon_path = "assets/brand/aurex-icon.ico";
        println!("cargo:rerun-if-changed={icon_path}");
        if std::path::Path::new(icon_path).exists() {
            let mut res = winres::WindowsResource::new();
            res.set_icon(icon_path);
            res.set("ProductName", "AUREX");
            res.set("FileDescription", "AUREX — Beyond Downloading.");
            res.set("CompanyName", "AUREX");
            res.set("LegalCopyright", "Copyright (c) 2026 AUREX");
            let _ = res.compile();
        }
    }
}
