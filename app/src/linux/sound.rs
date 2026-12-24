//! What plays, and its sound, on Linux.
use super::{notices::bus, program_of, pulse::{self, helper}};
use crate::{beat::{Tracker, RATE}, browser, os::download, unix::cover, Button};
use std::{collections::HashMap, fs, io::{self, ErrorKind, Read}, os::fd::AsRawFd, process::Child, time::{Duration, Instant}};
use zbus::{blocking::Proxy, zvariant::{OwnedValue, Value}};

pub type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;

pub struct Player { pub exe: String, pub process: u32, pub loud: bool, index: u64 }

/// Every program that has sound open, on any speaker or headphones.
pub fn players() -> Result<Vec<Player>> {
    Ok(pulse::playing().into_iter().map(|s| Player { exe: s.exe, process: s.process, loud: s.open, index: s.index }).collect())
}

/// A recording of what one program plays.
pub struct Ear { exe: String, process: u32, from: Option<Child>, rest: Vec<u8>, tried: Instant }

impl Ear {
    pub fn open(player: &Player) -> Result<Ear> {
        Ok(Ear { exe: player.exe.clone(), process: player.process, from: Some(record(player.index)?), rest: Vec::new(), tried: Instant::now() })
    }

    /// Hands over what was played since the last time.
    pub fn hear(&mut self, to: &mut Tracker) -> Result<()> {
        let Some(from) = &mut self.from else {
            // Some music apps start a new one for every song.
            if self.tried.elapsed() > Duration::from_millis(500) {
                self.tried = Instant::now();
                self.rest.clear();
                self.from = players()?.iter().find(|p| p.loud && p.process == self.process && p.exe == self.exe).and_then(|p| record(p.index).ok());
            }
            return Ok(());
        };
        let mut part = [0; 16384];
        loop {
            match from.stdout.as_mut().unwrap().read(&mut part) {
                Ok(0) => { let _ = from.wait(); self.from = None; break }
                Ok(n) => self.rest.extend(&part[..n]),
                Err(e) if e.kind() == ErrorKind::WouldBlock => break,
                Err(e) => return Err(e.into()),
            }
        }
        let whole = self.rest.len() / 8 * 8;
        let number = |b: &[u8]| f32::from_ne_bytes([b[0], b[1], b[2], b[3]]);
        to.feed(self.rest[..whole].chunks_exact(8).map(|b| (number(b) + number(&b[4..])) / 2.0));
        self.rest.drain(..whole);
        Ok(())
    }
}
impl Drop for Ear {
    fn drop(&mut self) { if let Some(c) = &mut self.from { let _ = c.kill(); let _ = c.wait(); } }
}

fn record(index: u64) -> io::Result<Child> {
    let kind = if cfg!(target_endian = "little") { "--format=float32le" } else { "--format=float32be" };
    let c = helper("parec", &["--raw", kind, &format!("--rate={RATE}"), "--channels=2", "--latency-msec=30", "--client-name=Grodd", &format!("--monitor-stream={index}")])?;
    let f = c.stdout.as_ref().unwrap().as_raw_fd();
    unsafe { libc::fcntl(f, libc::F_SETFL, libc::fcntl(f, libc::F_GETFL) | libc::O_NONBLOCK); }
    Ok(c)
}

// ------------------------------------------------------------- what is on
const NAMES: &str = "org.mpris.MediaPlayer2.";
fn session<'a>(name: String) -> zbus::Result<Proxy<'a>> { Proxy::new(bus()?, name, "/org/mpris/MediaPlayer2", "org.mpris.MediaPlayer2.Player") }

/// Everything with music buttons: what it calls itself, and the way to talk to it.
fn sessions() -> Result<Vec<(String, Proxy<'static>)>> {
    let all: Vec<String> = bus()?.call_method(Some("org.freedesktop.DBus"), "/org/freedesktop/DBus", Some("org.freedesktop.DBus"), "ListNames", &())?.body().deserialize()?;
    let mut out = Vec::new();
    for name in all { if let Some(id) = name.strip_prefix(NAMES) { out.push((id.to_lowercase(), session(name.clone())?)) } }
    Ok(out)
}
fn is_playing(s: &Proxy) -> bool { s.get_property::<String>("PlaybackStatus").is_ok_and(|p| p == "Playing") }

/// If it is this program that calls itself that. Chrome, for one, uses another name.
fn is_from(exe: &str, id: &str, s: &Proxy) -> bool {
    let bare = |e: &str| e.to_lowercase().trim_end_matches(".exe").to_string();
    let name = bare(exe);
    let process = || bus()?.call_method(Some("org.freedesktop.DBus"), "/org/freedesktop/DBus", Some("org.freedesktop.DBus"), "GetConnectionUnixProcessID", &s.destination().as_str())?.body().deserialize::<u32>();
    !name.is_empty() && (id.contains(&name) || process().ok().and_then(program_of).is_some_and(|p| bare(&p.1) == name))
}

/// What a program says that it plays.
pub struct Playing { pub title: String, pub artist: String, pub album: String, pub length: f64, by: String, picture: String, at: Option<(f64, Instant)> }
impl Playing {
    /// Whose album it is.
    pub fn by(&self) -> String { self.by.clone() }
    pub fn cover(&self) -> Option<scene::Cover> {
        if let Some(file) = self.picture.strip_prefix("file://") { return cover(&fs::read(unescape(file)).ok()?) }
        let (host, path) = self.picture.strip_prefix("https://")?.split_once('/')?;
        cover(&download(host, &format!("/{path}"), 10_000_000)?)
    }
    /// How far into the song it is.
    pub fn passed(&self) -> Option<f64> { self.at.map(|(at, when)| at + when.elapsed().as_secs_f64()) }
}

fn unescape(text: &str) -> String {
    let (b, mut out, mut i) = (text.as_bytes(), Vec::new(), 0);
    while i < b.len() {
        let code = (b[i] == b'%').then(|| text.get(i + 1..i + 3).and_then(|h| u8::from_str_radix(h, 16).ok())).flatten();
        out.push(code.unwrap_or(b[i]));
        i += if code.is_some() { 3 } else { 1 };
    }
    String::from_utf8_lossy(&out).into_owned()
}

fn text(v: Option<&OwnedValue>) -> String {
    match v.map(|v| &**v) {
        Some(Value::Str(s)) => s.to_string(),
        Some(Value::Array(a)) => a.iter().filter_map(|v| if let Value::Str(s) = v { Some(s.to_string()) } else { None }).collect::<Vec<_>>().join(", "),
        _ => String::new(),
    }
}
/// Lengths are in millionths of a second, in whichever kind of number.
fn seconds(v: Option<&OwnedValue>) -> f64 {
    match v.map(|v| &**v) { Some(Value::I64(n)) => *n as f64 / 1e6, Some(Value::U64(n)) => *n as f64 / 1e6, Some(Value::F64(n)) => n / 1e6, _ => 0.0 }
}

/// What this program plays now. With `songs`, only when that is a song.
pub fn playing(exe: &str, songs: bool) -> Result<Option<Playing>> {
    for (id, s) in sessions()? {
        if !is_from(exe, &id, &s) || !is_playing(&s) { continue }
        let about: HashMap<String, OwnedValue> = s.get_property("Metadata").unwrap_or_default();
        let get = |key: &str| text(about.get(key));
        let (mut title, mut artist, album, length) = (get("xesam:title"), get("xesam:artist"), get("xesam:album"), seconds(about.get("mpris:length")));
        if songs {
            let Some(song) = browser::song(&title, &artist, &album, length) else { continue };
            (title, artist) = song;
        }
        // Some always say 0, which is no use.
        let at = s.get_property::<i64>("Position").ok().filter(|p| *p > 0).map(|p| (p as f64 / 1e6, Instant::now()));
        return Ok(Some(Playing { title, artist, album, length, by: get("xesam:albumArtist"), picture: get("mpris:artUrl"), at }));
    }
    Ok(None)
}

/// Previous, pause and next. `choose` picks who it is for, from what they call themselves
/// and if they are playing.
pub fn press(button: Button, choose: &dyn Fn(&[(String, bool)]) -> Option<usize>) -> Result<()> {
    let all = sessions()?;
    let told = all.iter().map(|(id, s)| (id.split(".instance").next().unwrap_or(id).to_string(), is_playing(s))).collect::<Vec<_>>();
    let Some(i) = choose(&told).or_else(|| told.iter().position(|t| t.1)).or((!all.is_empty()).then_some(0)) else { return Ok(()) };
    let what = match button { Button::Previous => "Previous", Button::Pause => "PlayPause", Button::Next => "Next", Button::View => return Ok(()) };
    all[i].1.call_method(what, &())?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_an_address() {
        assert_eq!(unescape("/tmp/a%20b/%C3%A5.png"), "/tmp/a b/å.png");
        assert_eq!(unescape("/100%"), "/100%");
    }

    /// Needs something that plays a click twice a second, as tools/linux-test.sh does:
    /// cargo test hears_a_program -- --ignored
    #[test]
    #[ignore]
    fn hears_a_program() {
        let exe = std::env::var("COMPANION_ONLY").unwrap();
        let p = players().unwrap().into_iter().find(|p| p.exe == exe && p.loud).expect("it plays");
        let (mut ear, mut t, opened) = (Ear::open(&p).unwrap(), Tracker::default(), Instant::now());
        let mut listen = |t: &mut Tracker| { ear.hear(t).unwrap(); std::thread::sleep(Duration::from_millis(10)) };
        // The test's speaker is one that works ahead, so it can take a moment.
        while t.steps == 0 && opened.elapsed() < Duration::from_secs(5) { listen(&mut t) }
        let (start, first) = (Instant::now(), t.steps);
        println!("the first sound after {:?}", opened.elapsed());
        for second in 1..=14 {
            while start.elapsed() < Duration::from_secs(second) { listen(&mut t) }
            let late = second as f64 * 100.0 - (t.steps - first) as f64;
            assert!(late.abs() < 12.0, "{late} hundredths of a second behind after {second} seconds");
        }
        let every = t.beat().expect("a beat").period;
        assert!([25.0, 50.0, 100.0].iter().any(|p| (every - p).abs() < 1.0), "{every}");
    }

    /// The same, with a player that says what it plays.
    #[test]
    #[ignore]
    fn hears_what_is_on() {
        let p = playing(&std::env::var("COMPANION_ONLY").unwrap(), false).unwrap().expect("it plays");
        assert_eq!((&*p.title, &*p.artist, &*p.album), ("Test song", "Kanye West", "Graduation"));
        assert!(p.passed().is_some_and(|s| s > 0.0) && p.length > 10.0, "{:?} of {}", p.passed(), p.length);
    }
}
