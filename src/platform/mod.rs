//! Operating-system integration boundary.

#[cfg(any(windows, target_os = "macos"))]
pub mod host;
#[cfg(any(windows, target_os = "macos"))]
mod log_pump;

#[cfg(target_os = "linux")]
pub mod linux;
#[cfg(target_os = "macos")]
pub mod macos;
#[cfg(windows)]
pub mod windows;

#[cfg(target_os = "linux")]
pub use linux::atomic_replace_file;
#[cfg(target_os = "macos")]
pub use macos::atomic_replace_file;
#[cfg(windows)]
pub use windows::atomic_replace_file;

#[cfg(not(any(windows, target_os = "linux", target_os = "macos")))]
pub fn atomic_replace_file(
    source: &std::path::Path,
    destination: &std::path::Path,
) -> std::io::Result<()> {
    std::fs::rename(source, destination)
}

#[cfg(target_os = "macos")]
pub(crate) use macos::write_new_token;

#[cfg(not(target_os = "macos"))]
pub(crate) fn write_new_token(path: &std::path::Path, token: &str) -> std::io::Result<()> {
    use std::io::Write;
    let mut file = std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(path)?;
    writeln!(file, "{token}")?;
    file.sync_all()
}
