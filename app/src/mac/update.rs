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

/// Takes the app out of the disk image, and puts it where the old one is.
fn swap(setup: &Path, home: &Path) -> Result<(), &'static str> {
    let (disk, new, old) = (setup.with_file_name("disk"), home.with_file_name("Grodd (new).app"), home.with_file_name("Grodd (old).app"));
    let s = |t: &'static str| OsStr::new(t);
    let _ = fs::create_dir_all(&disk);
    if !run("/usr/bin/hdiutil", &[s("attach"), s("-nobrowse"), s("-readonly"), s("-noautoopen"), s("-mountpoint"), disk.as_os_str(), setup.as_os_str()]) { return Err("The update could not be opened") }
    let _ = (fs::remove_dir_all(&new), fs::remove_dir_all(&old));
    let copied = run("/usr/bin/ditto", &[disk.join("Grodd.app").as_os_str(), new.as_os_str()]);
    run("/usr/bin/hdiutil", &[s("detach"), s("-force"), disk.as_os_str()]);
    if !copied || fs::rename(home, &old).is_err() { let _ = fs::remove_dir_all(&new); return Err("macOS did not allow the installation. Put the new Grodd in Applications yourself") }
    if fs::rename(&new, home).is_err() { let _ = fs::rename(&old, home); return Err("The update was not installed") }
    let _ = fs::remove_dir_all(&old);
    Ok(())
}

/// Installs it and starts the new one. Tells what went wrong.
pub fn put_in_place(setup: &Path, home: &Path) -> &'static str {
    if let Err(e) = swap(setup, home) { return e }
    // The new one asks this one to close, and then takes its place.
    super::launch("/bin/sh", &[OsStr::new("-c"), OsStr::new("\"$0/Contents/MacOS/Grodd\" --quit; exec /usr/bin/open \"$0\""), home.as_os_str()]);
    sleep(Duration::from_secs(15));
    "The update is installed. Quit Grodd and open it again"
}

/// Needs a disk image: GRODD_DMG=$PWD/Grodd.dmg cargo test swaps_the_app -- --ignored
#[cfg(test)]
#[test]
#[ignore]
fn swaps_the_app() {
    let at = env::temp_dir().join(format!("grodd-swap-{}", std::process::id()));
    let home = at.join("Applications/Grodd.app");
    fs::create_dir_all(&home).unwrap();
    fs::write(home.join("old"), "x").unwrap();
    let setup = at.join("Grodd.dmg");
    fs::copy(env::var_os("GRODD_DMG").unwrap(), &setup).unwrap();
    swap(&setup, &home).unwrap();
    assert!(home.join("Contents/MacOS/Grodd").is_file() && !home.join("old").exists());
    assert!(run("/usr/bin/codesign", &[OsStr::new("--verify"), OsStr::new("--strict"), home.as_os_str()]), "still whole");
    assert_eq!(fs::read_dir(at.join("Applications")).unwrap().count(), 1, "nothing left behind");
    assert!(!at.join("disk/Grodd.app").exists(), "ejected");
    // And one that is broken leaves the old one alone.
    fs::write(&setup, "not a disk image").unwrap();
    assert!(swap(&setup, &home).is_err() && home.join("Contents/MacOS/Grodd").is_file());
    fs::remove_dir_all(at).unwrap();
}
