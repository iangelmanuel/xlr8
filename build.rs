//! Embeds the xlr8 icon and version info in the Windows executable.

fn main() {
    println!("cargo:rerun-if-changed=build.rs");
    println!("cargo:rerun-if-changed=Cargo.toml");
    println!("cargo:rerun-if-changed=assets/logo/xlr8.ico");
    #[cfg(windows)]
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows") {
        let mut res = winresource::WindowsResource::new();
        res.set_icon("assets/logo/xlr8.ico");
        res.set(
            "FileDescription",
            "xlr8 — GPU-accelerated terminal emulator",
        );
        res.set("ProductName", "xlr8");
        res.set("OriginalFilename", "xlr8.exe");
        res.set("InternalName", "xlr8");
        res.set(
            "LegalCopyright",
            "Copyright (c) 2026 Angel DM (MIT License)",
        );
        res.set("CompanyName", "xlr8");
        if let Err(err) = res.compile() {
            // A missing resource compiler only loses the icon and version info.
            println!("cargo:warning=xlr8 Windows resources not embedded: {err}");
        }
    }
}
