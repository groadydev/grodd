//! What the app asks Linux for directly.
pub mod cable;
pub mod health;
pub mod notices;
mod pulse;
pub mod sound;
pub mod update;
mod wayland;
pub mod window;
mod x11;

pub use crate::{unix::{covered, download, fetch, games, home, ready, sha256, today, Bell}, Program, Seen, Today};
use crate::unix::launch;
use std::{collections::HashMap, env, ffi::OsStr, fs::{self, File, OpenOptions}, io::Read, os::unix::fs::OpenOptionsExt, path::{Path, PathBuf}, sync::Mutex, time::{Duration, Instant}};

/// Which system this is, for the window.
pub const SYSTEM: &str = "linux";

// ---------------------------------------------------------------- programs
fn split(path: &str) -> Option<(String, String)> { path.rsplit_once('/').map(|(f, e)| (f.into(), e.into())) }

/// The folder and file name of a running program. For a Windows game, that is the game and
/// not what runs it.
pub fn program_of(id: u32) -> Option<(String, String)> {
    let at = Path::new("/proc").join(id.to_string());
    let read = |name: &str| fs::read(at.join(name)).map(|b| b.split(|c| *c == 0).map(|p| String::from_utf8_lossy(p).into_owned()).collect::<Vec<_>>()).unwrap_or_default();
    let line = read("cmdline");
    let exe = fs::read_link(at.join("exe")).ok().map(|p| p.to_string_lossy().trim_end_matches(" (deleted)").to_string());
    let (folder, name) = exe.as_deref().and_then(split).or_else(|| split(line.first()?))?;
    if name.starts_with("wine") {
        let first = line.first().filter(|a| a.to_lowercase().ends_with(".exe"))?;
        let own = |key: &str| read("environ").iter().find_map(|v| v.strip_prefix(key)?.strip_prefix('=').map(String::from));
        return Some(windows_program(first, own("WINEPREFIX").as_deref(), fs::read_link(at.join("cwd")).ok().as_deref()));
    }
    // One in a language like Python is the file it runs.
    if ["python", "gjs", "perl"].iter().any(|l| name.starts_with(l)) {
        if let Some(script) = line.iter().skip(1).find(|a| !a.starts_with('-') && !a.is_empty()) { return split(script).or(Some((String::new(), script.clone()))) }
    }
    Some((folder, name))
}

/// Z:\home\me\game.exe is /home/me/game.exe, and the other drives are links in Wine's folder.
fn windows_program(path: &str, prefix: Option<&str>, here: Option<&Path>) -> (String, String) {
    let path = path.replace('\\', "/");
    let (folder, exe) = path.rsplit_once('/').unwrap_or(("", &path));
    let place = match folder.split_once(':') {
        Some((drive, rest)) if drive.eq_ignore_ascii_case("z") => if rest.is_empty() { "/".into() } else { rest.to_string() },
        Some((drive, rest)) => match prefix {
            Some(p) => { let link = Path::new(p).join("dosdevices").join(format!("{}:", drive.to_lowercase())); format!("{}{rest}", fs::canonicalize(&link).unwrap_or(link).display()) }
            None => folder.to_string(),
        },
        None if folder.is_empty() => here.map_or(String::new(), |h| h.to_string_lossy().into_owned()),
        None => folder.to_string(),
    };
    (place, exe.to_string())
}

/// A window under Wayland only says which app it is, so this looks for the program.
fn program_named(app: &str) -> Option<(String, String, u32)> {
    type Known = HashMap<String, (Instant, Option<(String, String, u32)>)>;
    static KNOWN: Mutex<Option<Known>> = Mutex::new(None);
    let mut known = KNOWN.lock().unwrap();
    let known = known.get_or_insert_default();
    if let Some((_, p)) = known.get(app).filter(|(at, _)| at.elapsed() < Duration::from_secs(10)) { return p.clone() }
    let name = app.rsplit('.').next().unwrap_or(app).to_lowercase();
    let found = fs::read_dir("/proc").into_iter().flatten().flatten().filter_map(|e| e.file_name().to_str()?.parse::<u32>().ok()).filter_map(|id| {
        let (folder, exe) = program_of(id)?;
        let e = exe.to_lowercase();
        (e == name || e == app.to_lowercase() || e.split(['-', '.']).next() == Some(&name)).then_some((folder, exe, id))
    }).min_by_key(|p| p.2); // the one that started the others
    if known.len() > 200 { known.clear() }
    known.insert(app.into(), (Instant::now(), found.clone()));
    found
}

pub fn look() -> Seen {
    let (old, new) = (x11::look(), wayland::look());
    let (mut open, mut front) = (old.windows, old.front);
    if let Some(all) = new.windows {
        // Programs made for X11 are in both lists, and only X11 says which program it is.
        let (mut out, mut top) = (Vec::new(), None);
        for w in all {
            let p = open.iter().find(|o| o.title == w.title && !w.title.is_empty()).cloned().unwrap_or_else(|| {
                let own = w.app.rsplit('.').next().unwrap_or(&w.app);
                let (folder, exe, process) = program_named(&w.app).unwrap_or((String::new(), own.into(), 0));
                Program { exe, title: w.title.clone(), folder, process }
            });
            if w.front { top = Some(p.clone()) }
            out.push(p);
        }
        (open, front) = (out, top);
    }
    let idle = new.idle.or_else(wayland::gnome_idle).or(old.idle).unwrap_or(0.0);
    Seen { front, open, idle, ..Seen::default() }
}

/// Notices when a controller is used.
#[derive(Default)]
pub struct Pads { open: HashMap<PathBuf, (File, HashMap<u8, i16>)>, used: Option<f64> }
impl Pads {
    /// How long ago that was, in seconds.
    pub fn look(&mut self, now: f64) -> Option<f64> {
        let there = fs::read_dir("/dev/input").into_iter().flatten().flatten().map(|e| e.path()).filter(|p| p.file_name().is_some_and(|n| n.to_string_lossy().starts_with("js"))).collect::<Vec<_>>();
        self.open.retain(|p, _| there.contains(p));
        for p in there {
            if self.open.contains_key(&p) { continue }
            if let Ok(f) = OpenOptions::new().read(true).custom_flags(libc::O_NONBLOCK).open(&p) { self.open.insert(p, (f, HashMap::new())); }
        }
        let (mut used, mut gone) = (false, Vec::new());
        for (path, (file, sticks)) in &mut self.open {
            let mut events = [0; 8 * 64];
            loop {
                match file.read(&mut events) {
                    Ok(n) if n >= 8 => for e in events[..n].chunks_exact(8) { used |= moved(e, sticks) },
                    Err(e) if e.kind() != std::io::ErrorKind::WouldBlock => { gone.push(path.clone()); break }
                    _ => break,
                }
            }
        }
        for p in gone { self.open.remove(&p); }
        if used { self.used = Some(now) }
        self.used.map(|at| now - at)
    }
}

/// Four bytes of time, two of how far, one of what kind, and one of which.
fn moved(event: &[u8], sticks: &mut HashMap<u8, i16>) -> bool {
    let (value, kind, which) = (i16::from_le_bytes([event[4], event[5]]), event[6], event[7]);
    match kind {
        1 => true,
        2 => { // sticks are never quite still, so small moves do not count
            let far = (value as i32 - *sticks.get(&which).unwrap_or(&0) as i32).abs() > 6000;
            if far { sticks.insert(which, value); }
            far
        }
        0x82 => { sticks.insert(which, value); false } // how it was when it was opened
        _ => false,
    }
}

// ----------------------------------------------------------------- desktop
/// Where programs keep what is theirs.
pub fn data() -> Option<PathBuf> {
    env::var_os("XDG_DATA_HOME").map(PathBuf::from).filter(|p| p.is_absolute()).or_else(|| Some(home()?.join(".local/share")))
}

fn autostart() -> Option<PathBuf> {
    let settings = env::var_os("XDG_CONFIG_HOME").map(PathBuf::from).filter(|p| p.is_absolute()).or_else(|| Some(home()?.join(".config")))?;
    Some(settings.join("autostart/grodd.desktop"))
}
fn starter() -> Option<String> {
    Some(format!("[Desktop Entry]\nType=Application\nName=Grodd\nIcon=grodd\nExec=\"{}\" --background\nX-GNOME-Autostart-enabled=true\n", env::current_exe().ok()?.display()))
}
pub fn at_login() -> bool { autostart().and_then(|f| fs::read_to_string(f).ok()).is_some_and(|t| Some(t) == starter()) }
pub fn set_login(on: bool) -> Result<(), String> {
    let (file, text) = autostart().zip(starter()).ok_or("Linux did not say where your home folder is")?;
    let done = if on { fs::create_dir_all(file.parent().unwrap()).and_then(|_| fs::write(&file, text)) } else if file.exists() { fs::remove_file(&file) } else { Ok(()) };
    done.map_err(|e| format!("That could not be saved: {e}"))
}

/// Steam's own folder, which has moved over the years.
pub fn steam() -> Vec<PathBuf> {
    let Some(h) = home() else { return Vec::new() };
    let mut out: Vec<PathBuf> = [".local/share/Steam", ".steam/steam", ".var/app/com.valvesoftware.Steam/.local/share/Steam", "snap/steam/common/.local/share/Steam"].iter().filter_map(|p| fs::canonicalize(h.join(p)).ok()).collect();
    out.dedup();
    out
}

/// Unpacks a zip file. False when it is damaged.
pub fn unpack(file: &Path, to: &Path) -> std::io::Result<bool> {
    let file = File::open(file)?;
    Ok(zip::ZipArchive::new(file).is_ok_and(|mut z| z.extract(to).is_ok()))
}

/// Opens a page in the user's own browser.
pub fn browse(url: &str) { launch("xdg-open", &[OsStr::new(url)]) }

/// Shows a file in its folder.
pub fn reveal(file: &Path) { if let Some(folder) = file.parent() { launch("xdg-open", &[folder.as_os_str()]) } }

pub fn alert(text: &str) {
    use gtk::prelude::*;
    eprintln!("{text}");
    if gtk::init().is_err() { return }
    let sign = gtk::MessageDialog::new(None::<&gtk::Window>, gtk::DialogFlags::MODAL, gtk::MessageType::Error, gtk::ButtonsType::Close, text);
    sign.set_title(crate::NAME);
    sign.run();
    sign.close();
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn knows_a_windows_game() {
        let is = |path: &str, prefix: Option<&str>, here: Option<&Path>| { let (f, e) = windows_program(path, prefix, here); format!("{f}|{e}") };
        assert_eq!(is(r"Z:\home\me\steamapps\common\Cyberpunk 2077\bin\x64\Cyberpunk2077.exe", None, None), "/home/me/steamapps/common/Cyberpunk 2077/bin/x64|Cyberpunk2077.exe");
        assert_eq!(is(r"C:\Games\a.exe", Some("/no/prefix"), None), "/no/prefix/dosdevices/c:/Games|a.exe");
        assert_eq!(is("game.exe", None, Some(Path::new("/home/me"))), "/home/me|game.exe");
    }

    #[test]
    fn knows_this_program() {
        let (folder, exe) = program_of(std::process::id()).unwrap();
        assert_eq!(Path::new(&folder).join(exe), env::current_exe().unwrap());
        assert_eq!(program_of(u32::MAX), None);
    }

    #[test]
    fn notices_a_controller() {
        let mut s = HashMap::new();
        let mut e = |value: i16, kind: u8, which: u8| { let v = value.to_le_bytes(); moved(&[0, 0, 0, 0, v[0], v[1], kind, which], &mut s) };
        assert!(!e(0, 0x81, 0) && !e(-32767, 0x82, 2), "plugged in is not used");
        assert!(!e(900, 2, 0) && !e(-32000, 2, 2), "a loose stick, and a trigger at rest");
        assert!(e(1, 1, 0) && e(20000, 2, 0) && !e(20100, 2, 0) && e(0, 2, 0));
    }
}
