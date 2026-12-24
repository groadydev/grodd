//! Puts a new version in place of this one.
use std::{env, ffi::OsStr, fs, path::{Path, PathBuf}, process::{Command, Stdio}, thread::sleep, time::Duration};

/// The file on GitHub.
pub const SETUP: &str = "Grodd.dmg";

/// Where the app is, unless it runs from the disk image, or from the copy that macOS makes
/// of an app that was never moved.
pub fn installed() -> Option<PathBuf> {
    let own = env::current_exe().ok()?;
    let app = own.ancestors().nth(3).filter(|a| a.extension().is_some_and(|e| e == "app"))?;
    let away = ["/Volumes/", "/AppTranslocation/"].iter().any(|p| app.to_string_lossy().contains(p));
    (!away).then(|| app.to_path_buf())
}

fn run(program: &str, with: &[&OsStr]) -> bool {
    Command::new(program).args(with).stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null()).status().is_ok_and(|s| s.success())
}

/// Takes the app out of the disk image, and starts the new one. Tells what went wrong.
pub fn put_in_place(setup: &Path, home: &Path) -> &'static str {
    let (disk, new, old) = (setup.with_file_name("disk"), home.with_file_name("Grodd (new).app"), home.with_file_name("Grodd (old).app"));
    let s = |t: &'static str| OsStr::new(t);
    let _ = fs::create_dir_all(&disk);
    if !run("/usr/bin/hdiutil", &[s("attach"), s("-nobrowse"), s("-readonly"), s("-noautoopen"), s("-mountpoint"), disk.as_os_str(), setup.as_os_str()]) { return "The update could not be opened" }
    let _ = (fs::remove_dir_all(&new), fs::remove_dir_all(&old));
    let copied = run("/usr/bin/ditto", &[disk.join("Grodd.app").as_os_str(), new.as_os_str()]);
    run("/usr/bin/hdiutil", &[s("detach"), s("-force"), disk.as_os_str()]);
    if !copied { let _ = fs::remove_dir_all(&new); return "macOS did not allow the installation. Put the new Grodd in Applications yourself" }
    if fs::rename(home, &old).is_err() { let _ = fs::remove_dir_all(&new); return "macOS did not allow the installation. Put the new Grodd in Applications yourself" }
    if fs::rename(&new, home).is_err() { let _ = fs::rename(&old, home); return "The update was not installed" }
    let _ = fs::remove_dir_all(&old);
    // The new one asks this one to close, and then takes its place.
    super::launch("/bin/sh", &[s("-c"), s("\"$0/Contents/MacOS/Grodd\" --quit; exec /usr/bin/open \"$0\""), home.as_os_str()]);
    sleep(Duration::from_secs(15));
    "The update is installed. Quit Grodd and open it again"
}
