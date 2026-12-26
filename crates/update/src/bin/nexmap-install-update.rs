//! Installs a new version of NexMap as the administrator. See `src/admin.rs`.

#[cfg(target_os = "linux")]
fn main() -> std::process::ExitCode {
    nexmap_update::admin::main()
}

#[cfg(not(target_os = "linux"))]
fn main() {}
