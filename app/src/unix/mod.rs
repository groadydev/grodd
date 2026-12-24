//! What Linux and macOS have in common.
pub mod cable;
pub mod health;
pub mod window;

use crate::Today;
use sha2::{Digest, Sha256};
use std::{env, ffi::OsStr, fs, io::{Read, Write}, os::unix::net::{UnixListener, UnixStream}, path::PathBuf, process::{Command, Stdio}, thread::{park, spawn}, time::Duration};

/// Only Windows needs something on every thread.
pub fn ready() {}

/// Neither tells if another window lies over this one, so it says no.
pub fn covered(_window: isize) -> bool { false }

/// Neither keeps a list of games. Those from the shops are known by their folder.
pub fn games() -> Vec<String> { Vec::new() }

pub fn home() -> Option<PathBuf> { env::var_os("HOME").map(PathBuf::from).filter(|h| h.is_absolute()) }

pub fn today() -> Today {
    let mut t = unsafe { std::mem::zeroed::<libc::tm>() };
    unsafe { let now = libc::time(std::ptr::null_mut()); libc::localtime_r(&now, &mut t); }
    Today { hour: t.tm_hour as u16, minute: t.tm_min as u16, weekday: t.tm_wday as u16, day: t.tm_mday as u16, month: t.tm_mon as u16 + 1, year: (t.tm_year + 1900) as u16 }
}

// ---------------------------------------------------------------- programs
/// What a program writes, if it ends well.
pub fn output(program: &str, with: &[&str]) -> Option<Vec<u8>> {
    let out = Command::new(program).args(with).env("LC_ALL", "C").stdin(Stdio::null()).stderr(Stdio::null()).output().ok()?;
    out.status.success().then_some(out.stdout)
}

/// Starts a program and does not wait for it.
pub fn launch(program: &str, with: &[&OsStr]) {
    let Ok(mut child) = Command::new(program).args(with).stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null()).spawn() else { return };
    spawn(move || child.wait());
}

// --------------------------------------------------------------------- web
pub fn fetch(host: &str, path: &str) -> Option<String> {
    String::from_utf8(download(host, path, 1_000_000)?).ok()
}

/// Gets something over HTTPS, with curl, which uses the certificates and proxy of the
/// system. None if that fails, or if it is larger than `most` bytes.
pub fn download(host: &str, path: &str, most: usize) -> Option<Vec<u8>> {
    // The first one leaves out the settings that somebody may have for curl.
    let got = output("curl", &["--disable", "--silent", "--fail", "--globoff", "--location", "--proto", "=https", "--proto-redir", "=https", "--user-agent", "grodd",
        "--connect-timeout", "10", "--speed-time", "10", "--speed-limit", "1", "--max-filesize", &most.to_string(), "--url", &format!("https://{host}{path}")])?;
    (got.len() <= most).then_some(got)
}

pub fn sha256(data: &[u8]) -> Option<String> {
    Some(Sha256::digest(data).iter().map(|b| format!("{b:02x}")).collect())
}

/// A picture in shades of grey, no larger than it needs to be.
pub fn cover(picture: &[u8]) -> Option<scene::Cover> {
    let p = image::load_from_memory(picture).ok()?;
    let p = if p.width().max(p.height()) > 640 { p.thumbnail(640, 640) } else { p }.to_rgba8();
    let grey = p.pixels().map(|p| { let [r, g, b, a] = p.0.map(f32::from); (0.299 * r + 0.587 * g + 0.114 * b) * a / 255.0 }).collect::<Vec<_>>();
    crate::cover::simplify(&grey, p.width() as usize, p.height() as usize)
}

// ------------------------------------------------------------- only one copy
/// Rings when somebody starts the app again, so the first copy can come forward. It is a
/// socket that only this account can reach.
pub struct Bell { door: Option<UnixListener>, file: PathBuf }
impl Bell {
    /// None when another copy is running already. That one has been rung.
    pub fn first(name: &str) -> Option<Bell> {
        let (bell, others) = Bell::new(name);
        if !others { return Some(bell) }
        bell.ring();
        None
    }
    /// The bell with this name, and whether another copy had it already.
    pub fn new(name: &str) -> (Bell, bool) {
        let place = env::var_os("XDG_RUNTIME_DIR").map(PathBuf::from).filter(|p| p.is_dir()).unwrap_or_else(env::temp_dir);
        let file = place.join(format!("grodd-{}-{}.sock", unsafe { libc::getuid() }, &sha256(name.as_bytes()).unwrap()[..12]));
        if UnixStream::connect(&file).is_ok() { return (Bell { door: None, file }, true) }
        let _ = fs::remove_file(&file); // from a copy that crashed
        (Bell { door: UnixListener::bind(&file).ok(), file }, false)
    }
    pub fn ring(&self) {
        if let Ok(mut to) = UnixStream::connect(&self.file) { let _ = to.write_all(b"!"); }
    }
    pub fn wait(&self) {
        let Some(door) = &self.door else { loop { park() } };
        // Somebody who only looks if there is a bell says nothing.
        for mut from in door.incoming().flatten() {
            let _ = from.set_read_timeout(Some(Duration::from_secs(1)));
            if from.read_exact(&mut [0]).is_ok() { return }
        }
    }
}
impl Drop for Bell {
    fn drop(&mut self) { if self.door.is_some() { let _ = fs::remove_file(&self.file); } }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn one_copy_at_a_time() {
        let name = format!("test-{}", std::process::id());
        let first = Bell::first(&name).unwrap();
        assert!(Bell::new(&name).1, "looking does not ring");
        let file = first.file.clone();
        let waits = spawn(move || first.wait());
        std::thread::sleep(Duration::from_millis(100));
        assert!(!waits.is_finished());
        assert!(Bell::first(&name).is_none());
        waits.join().unwrap();
        assert!(!file.exists() && !Bell::new(&name).1, "gone again");
    }

    #[test]
    fn makes_a_cover_of_a_picture() {
        let mut png = Vec::new();
        image::RgbaImage::from_fn(900, 900, |x, _| image::Rgba(if x < 450 { [20, 20, 20, 255] } else { [240, 240, 240, 255] })).write_to(&mut std::io::Cursor::new(&mut png), image::ImageFormat::Png).unwrap();
        assert!(cover(&png).unwrap().iter().all(|r| *r == !0 << 22 & (1 << 44) - 1));
        assert_eq!(cover(b"not a picture"), None);
    }

    #[test]
    fn knows_what_day_it_is() {
        let t = today();
        assert!(t.year >= 2026 && (1..=12).contains(&t.month) && (1..=31).contains(&t.day) && t.hour < 24 && t.weekday < 7);
    }
}
