//! Used by the build scripts of the two programs.

/// Give a Windows program its icon and the details Explorer, Task Manager
/// and Settings > Apps > Startup show.
pub fn windows_resource(description: &str) {
    let icon = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../../assets/icon/lenswright.ico"
    );
    println!("cargo:rerun-if-changed={icon}");
    println!("cargo:rerun-if-changed=build.rs");
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("windows") {
        return;
    }
    let mut resource = winresource::WindowsResource::new();
    resource
        .set_icon(icon)
        .set("ProductName", "Lenswright")
        .set("FileDescription", description)
        .set("CompanyName", "DracieVajko")
        .set("LegalCopyright", "MIT License");
    if let Err(error) = resource.compile() {
        // Works without it, for example with a toolchain that has no rc.exe.
        println!("cargo:warning=the program has no icon: {error}");
    }
}
