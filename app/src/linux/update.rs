//! Puts a new version in place of this one: a package, for Debian and what comes from it.
use std::{env, ffi::OsStr, path::{Path, PathBuf}, process::Command};

/// The file on GitHub for this kind of processor.
pub const SETUP: &str = if cfg!(target_arch = "aarch64") { "grodd_arm64.deb" } else { "grodd_amd64.deb" };
const HOME: &str = "/usr/bin/grodd";

/// Where the program is, if the package put it there.
pub fn installed() -> Option<PathBuf> {
    let own = env::current_exe().ok()?;
    let own = own.to_string_lossy().trim_end_matches(" (deleted)").to_string();
    (own == HOME && Path::new("/var/lib/dpkg/info/grodd.list").is_file()).then(|| HOME.into())
}

/// Asks for the password, installs it, and starts the new one. Tells what went wrong.
pub fn put_in_place(setup: &Path, _home: &Path) -> &'static str {
    let done = Command::new("pkexec").args(["env", "DEBIAN_FRONTEND=noninteractive", "apt-get", "install", "--yes"]).arg(setup).status();
    match done {
        Err(_) => return "Your desktop cannot ask for a password. Install the package from GitHub yourself",
        Ok(s) if s.code() == Some(126) || s.code() == Some(127) => return "Linux did not allow the installation",
        Ok(s) if !s.success() => return "The update was not installed",
        Ok(_) => {}
    }
    // The new one asks this one to close, and then takes its place.
    super::launch("setsid", &["--fork", "sh", "-c", "\"$0\" --quit; exec \"$0\"", HOME].map(OsStr::new));
    std::thread::sleep(std::time::Duration::from_secs(15));
    "The update is installed. Quit Grodd and open it again"
}
