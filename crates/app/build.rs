//! Gives the Windows program its icon and details.

fn main() -> std::io::Result<()> {
    println!("cargo:rerun-if-changed=../../packaging/windows/nexmap.ico");
    #[cfg(windows)]
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows") {
        winresource::WindowsResource::new()
            .set_icon("../../packaging/windows/nexmap.ico")
            .set("ProductName", "NexMap")
            .set("FileDescription", "NexMap")
            .set("CompanyName", "NetBlueprints")
            .compile()?;
    }
    Ok(())
}
