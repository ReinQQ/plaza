fn main() {
    #[cfg(windows)]
    {
        const ICON: &str = "assets/icons/icon.ico";
        println!("cargo:rerun-if-changed={ICON}");
        println!("cargo:rerun-if-changed=Cargo.toml");
        winresource::WindowsResource::new()
            .set_icon(ICON)
            .set("ProductName", "Nightwave Plaza")
            .set("FileDescription", "Nightwave Plaza")
            .set("InternalName", "nightwave-plaza")
            .set("OriginalFilename", "nightwave-plaza.exe")
            .set("FileVersion", env!("CARGO_PKG_VERSION"))
            .set("ProductVersion", env!("CARGO_PKG_VERSION"))
            .compile()
            .expect("failed to compile the Windows icon and version resources");
    }
}
