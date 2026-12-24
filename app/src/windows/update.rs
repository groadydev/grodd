//! Puts a new version in place of this one, with its installer.
use std::{env, path::{Path, PathBuf}, process::Command};

/// The file on GitHub.
pub const SETUP: &str = "Grodd.Setup.exe";

/// The program's folder, if the installer put it there.
pub fn installed() -> Option<PathBuf> {
    let folder = env::current_exe().ok()?.parent()?.to_path_buf();
    folder.join("unins000.exe").is_file().then_some(folder)
}

/// Lets the installer take over. Tells what went wrong, as it closes this program when all
/// is well.
pub fn put_in_place(setup: &Path, home: &Path) -> &'static str {
    let started = Command::new(setup).args(["/SILENT", "/SUPPRESSMSGBOXES", "/NORESTART", "/REOPEN=1"]).arg(format!("/DIR={}", home.display())).spawn();
    match started.map(|mut s| s.wait()) {
        Err(_) => "Windows did not let the installer start",
        Ok(_) => "The update was not installed",
    }
}
