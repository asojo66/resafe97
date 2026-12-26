//! Embeds the icon in the Windows executables.
fn main() {
    println!("cargo:rerun-if-changed=assets/icon.ico");
    #[cfg(windows)]
    if let Err(e) = winresource::WindowsResource::new().set_icon("assets/icon.ico").set("ProductName", "ReSafe97").set("FileDescription", "ReSafe97").compile() {
        println!("cargo:warning=building without an icon: {e}");
    }
}
