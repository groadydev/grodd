//! What plays, and its sound, on macOS. It hears only the music app itself, which macOS
//! asks your permission for the first time. The name of the song comes from Spotify and
//! Apple Music, which is another permission.
use super::program_of;
use crate::{beat::{Tracker, RATE}, os::download, unix::{cover, output}, Button};
use objc2::{class, msg_send, rc::{autoreleasepool, Allocated, Retained}, runtime::AnyObject};
use objc2_foundation::{NSArray, NSDictionary, NSNumber, NSString};
use serde_json::Value;
use std::{ffi::c_void, io::{BufRead, BufReader}, process::{Command, Stdio}, ptr::{null, null_mut}, sync::Mutex, thread::{sleep, spawn}, time::{Duration, Instant}};

#[derive(Debug)]
pub struct Error(#[allow(dead_code)] i32);
pub type Result<T> = std::result::Result<T, Error>;
fn good(status: i32) -> Result<()> { if status == 0 { Ok(()) } else { Err(Error(status)) } }

// -------------------------------------------------------------- Core Audio
#[repr(C)]
struct Address { what: u32, scope: u32, element: u32 }
#[repr(C)]
#[derive(Default)]
struct Format { rate: f64, id: u32, flags: u32, packet: u32, frames: u32, frame: u32, channels: u32, bits: u32, reserved: u32 }
#[repr(C)]
struct Buffer { channels: u32, size: u32, data: *const f32 }
#[repr(C)]
struct Buffers { count: u32, first: Buffer }
type Heard = extern "C" fn(u32, *const c_void, *const Buffers, *const c_void, *mut c_void, *const c_void, *mut c_void) -> i32;

#[link(name = "CoreAudio", kind = "framework")]
extern "C" {
    fn AudioObjectGetPropertyDataSize(object: u32, what: *const Address, extra: u32, with: *const c_void, size: *mut u32) -> i32;
    fn AudioObjectGetPropertyData(object: u32, what: *const Address, extra: u32, with: *const c_void, size: *mut u32, to: *mut c_void) -> i32;
    fn AudioHardwareCreateProcessTap(what: *const AnyObject, tap: *mut u32) -> i32;
    fn AudioHardwareDestroyProcessTap(tap: u32) -> i32;
    fn AudioHardwareCreateAggregateDevice(what: *const AnyObject, device: *mut u32) -> i32;
    fn AudioHardwareDestroyAggregateDevice(device: u32) -> i32;
    fn AudioDeviceCreateIOProcID(device: u32, call: Heard, with: *mut c_void, id: *mut *mut c_void) -> i32;
    fn AudioDeviceDestroyIOProcID(device: u32, id: *mut c_void) -> i32;
    fn AudioDeviceStart(device: u32, id: *mut c_void) -> i32;
    fn AudioDeviceStop(device: u32, id: *mut c_void) -> i32;
}

const fn code(name: &[u8; 4]) -> u32 { u32::from_be_bytes(*name) }
fn address(what: &[u8; 4]) -> Address { Address { what: code(what), scope: code(b"glob"), element: 0 } }
fn get<T: Default>(object: u32, what: &[u8; 4]) -> Result<T> {
    let (mut out, mut size) = (T::default(), size_of::<T>() as u32);
    good(unsafe { AudioObjectGetPropertyData(object, &address(what), 0, null(), &mut size, (&raw mut out).cast()) })?;
    Ok(out)
}

/// Every program that has to do with sound: its number in Core Audio, name and process.
fn programs() -> Result<Vec<(u32, String, u32)>> {
    let (what, mut size) = (address(b"prs#"), 0);
    good(unsafe { AudioObjectGetPropertyDataSize(1, &what, 0, null(), &mut size) })?;
    let mut all = vec![0u32; size as usize / 4];
    good(unsafe { AudioObjectGetPropertyData(1, &what, 0, null(), &mut size, all.as_mut_ptr().cast()) })?;
    all.truncate(size as usize / 4);
    Ok(all.into_iter().filter_map(|o| { let id = get::<i32>(o, b"ppid").ok()? as u32; Some((o, program_of(id)?.1, id)) }).collect())
}

pub struct Player { pub exe: String, pub process: u32, pub loud: bool }

/// Every program that has sound open, on any speaker or headphones.
pub fn players() -> Result<Vec<Player>> {
    Ok(programs()?.into_iter().map(|(o, exe, process)| Player { exe, process, loud: get::<u32>(o, b"piro").is_ok_and(|n| n != 0) }).collect())
}
/// Those that have the microphone open.
pub fn listening() -> Vec<String> {
    programs().unwrap_or_default().into_iter().filter(|p| get::<u32>(p.0, b"piri").is_ok_and(|n| n != 0)).map(|p| p.1).collect()
}

/// A recording of what one program plays.
pub struct Ear { tap: u32, device: u32, call: *mut c_void, heard: Box<Mutex<Vec<f32>>>, rate: f64, /** Between two samples, for another speed. */ at: f64, last: f32 }

extern "C" fn heard(_: u32, _: *const c_void, from: *const Buffers, _: *const c_void, _: *mut c_void, _: *const c_void, to: *mut c_void) -> i32 {
    unsafe {
        let (Some(from), to) = (from.as_ref(), &*to.cast::<Mutex<Vec<f32>>>()) else { return 0 };
        let all = std::slice::from_raw_parts(&from.first, from.count as usize);
        let Some(one) = all.first().filter(|b| !b.data.is_null() && b.channels > 0) else { return 0 };
        let mut to = to.lock().unwrap();
        if to.len() > 1 << 20 { return 0 } // nobody listens
        let of = |b: &Buffer| std::slice::from_raw_parts(b.data, b.size as usize / 4);
        // Left and right are either mixed together, or each on their own.
        match all.get(1).filter(|b| !b.data.is_null() && b.size == one.size) {
            Some(two) => to.extend(of(one).iter().zip(of(two)).map(|(l, r)| (l + r) / 2.0)),
            None => to.extend(of(one).chunks_exact(one.channels as usize).map(|c| c.iter().sum::<f32>() / c.len() as f32)),
        }
    }
    0
}

impl Ear {
    pub fn open(player: &Player) -> Result<Ear> {
        // The sound can come from a helper of the app.
        let all = programs()?.into_iter().filter(|p| p.1 == player.exe).map(|p| NSNumber::new_u32(p.0)).collect::<Vec<_>>();
        let mut ear = Ear { tap: 0, device: 0, call: null_mut(), heard: Box::default(), rate: RATE as f64, at: 0.0, last: 0.0 };
        autoreleasepool(|_| unsafe {
            let new: Allocated<AnyObject> = msg_send![class!(CATapDescription), alloc];
            let what: Retained<AnyObject> = msg_send![new, initStereoMixdownOfProcesses: &*NSArray::from_retained_slice(&all)];
            let _: () = msg_send![&*what, setPrivate: true];
            good(AudioHardwareCreateProcessTap(&*what, &mut ear.tap))?;
            let id: Retained<AnyObject> = msg_send![&*what, UUID];
            let id: Retained<NSString> = msg_send![&*id, UUIDString];
            // Only made of that, so no microphone can be part of it.
            let (text, yes) = (NSString::from_str, |on| NSNumber::new_bool(on));
            fn any<T: objc2::Message>(o: Retained<T>) -> Retained<AnyObject> { unsafe { Retained::cast_unchecked(o) } }
            let tap = NSDictionary::from_retained_objects(&[&*text("uid"), &*text("drift")], &[any(id.clone()), any(yes(true))]);
            let device = NSDictionary::from_retained_objects(&[&*text("uid"), &*text("name"), &*text("private"), &*text("stacked"), &*text("tapautostart"), &*text("taps")],
                &[any(text(&format!("grodd-{id}"))), any(text("Grodd")), any(yes(true)), any(yes(false)), any(yes(true)), any(NSArray::from_retained_slice(&[tap]))]);
            good(AudioHardwareCreateAggregateDevice((&*device as *const NSDictionary<_, _>).cast(), &mut ear.device))?;
            let format: Format = get(ear.tap, b"tfmt")?;
            if format.rate >= 8000.0 { ear.rate = format.rate }
            good(AudioDeviceCreateIOProcID(ear.device, heard, (&raw const *ear.heard).cast_mut().cast(), &mut ear.call))?;
            good(AudioDeviceStart(ear.device, ear.call))
        })?;
        Ok(ear)
    }

    /// Hands over what was played since the last time.
    pub fn hear(&mut self, to: &mut Tracker) -> Result<()> {
        let new = std::mem::take(&mut *self.heard.lock().unwrap());
        to.feed(self.fit(&new).into_iter());
        Ok(())
    }

    /// The same sound with RATE samples in a second.
    fn fit(&mut self, new: &[f32]) -> Vec<f32> {
        let step = self.rate / RATE as f64;
        let mut out = Vec::with_capacity((new.len() as f64 / step) as usize + 1);
        for &x in new {
            while self.at < 1.0 { out.push(self.last + (x - self.last) * self.at as f32); self.at += step }
            self.at -= 1.0;
            self.last = x;
        }
        out
    }
}
impl Drop for Ear {
    fn drop(&mut self) {
        unsafe {
            if !self.call.is_null() { AudioDeviceStop(self.device, self.call); AudioDeviceDestroyIOProcID(self.device, self.call); }
            if self.device != 0 { AudioHardwareDestroyAggregateDevice(self.device); }
            if self.tap != 0 { AudioHardwareDestroyProcessTap(self.tap); }
        }
    }
}

// ------------------------------------------------------------- what is on
/// The apps that tell what they play, by the names they have on this system.
const TELL: [&str; 2] = ["Spotify", "Music"];

/// Tells twice a second what is on, as one line each time. It never starts an app.
const ASK: &str = r#"
ObjC.import('Foundation');
const out = $.NSFileHandle.fileHandleWithStandardOutput;
const say = o => out.writeData($(JSON.stringify(o) + '\n').dataUsingEncoding($.NSUTF8StringEncoding));
for (;;) {
  const all = {}; let wait = 0.5;
  for (const name of ['Spotify', 'Music']) {
    try {
      const app = Application(name);
      if (!app.running()) continue;
      const one = all[name] = { playing: app.playerState() === 'playing' };
      if (!one.playing) continue;
      const t = app.currentTrack;
      Object.assign(one, { title: t.name(), artist: t.artist(), album: t.album(), by: t.albumArtist(), length: t.duration() / (name === 'Spotify' ? 1000 : 1), at: app.playerPosition() });
      if (name === 'Spotify') one.picture = t.artworkUrl();
    } catch (e) { if (e.errorNumber === -1743) wait = 30; }
  }
  say(all); delay(wait);
}
"#;

/// The last line, when it came, and when somebody asked for it.
struct Told { last: Option<(Value, Instant)>, asked: Option<Instant>, running: bool }
static TOLD: Mutex<Told> = Mutex::new(Told { last: None, asked: None, running: false });

/// What both apps say. The helper only runs while somebody asks.
fn told() -> Option<(Value, Instant)> {
    let mut t = TOLD.lock().unwrap();
    t.asked = Some(Instant::now());
    if !t.running {
        t.running = true;
        spawn(|| {
            if let Ok(mut c) = Command::new("/usr/bin/osascript").args(["-l", "JavaScript", "-e", ASK]).stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::null()).spawn() {
                for line in BufReader::new(c.stdout.take().unwrap()).lines().map_while(std::result::Result::ok) {
                    let mut t = TOLD.lock().unwrap();
                    if t.asked.is_none_or(|at| at.elapsed() > Duration::from_secs(10)) { break }
                    t.last = serde_json::from_str(&line).ok().map(|v| (v, Instant::now()));
                }
                let _ = (c.kill(), c.wait());
            }
            sleep(Duration::from_secs(1));
            let mut t = TOLD.lock().unwrap();
            (t.last, t.running) = (None, false);
        });
    }
    t.last.clone().filter(|l| l.1.elapsed() < Duration::from_secs(5))
}

/// What a program says that it plays.
pub struct Playing { pub title: String, pub artist: String, pub album: String, pub length: f64, by: String, picture: String, at: Option<f64>, told: Instant }
impl Playing {
    /// Whose album it is.
    pub fn by(&self) -> String { self.by.clone() }
    pub fn cover(&self) -> Option<scene::Cover> {
        if self.picture.is_empty() { // Apple Music gives the picture itself, written out as «data tdtaFFD8...»
            let text = output("/usr/bin/osascript", &["-e", "tell application \"Music\" to get raw data of artwork 1 of current track"])?;
            return cover(&picture(&String::from_utf8_lossy(&text))?);
        }
        let (host, path) = self.picture.strip_prefix("https://")?.split_once('/')?;
        cover(&download(host, &format!("/{path}"), 10_000_000)?)
    }
    /// How far into the song it is.
    pub fn passed(&self) -> Option<f64> { self.at.map(|at| at + self.told.elapsed().as_secs_f64()) }
}

fn picture(text: &str) -> Option<Vec<u8>> {
    let hex = text.trim().strip_prefix("«data ")?.strip_suffix('»')?.get(4..)?;
    (0..hex.len() / 2).map(|i| u8::from_str_radix(hex.get(i * 2..i * 2 + 2)?, 16).ok()).collect()
}

/// What this program plays now. Browsers do not tell here, so with `songs` it is nothing.
pub fn playing(exe: &str, songs: bool) -> Result<Option<Playing>> {
    let Some(name) = TELL.iter().find(|n| n.eq_ignore_ascii_case(exe)).filter(|_| !songs) else { return Ok(None) };
    let Some((all, when)) = told() else { return Ok(None) };
    let one = &all[*name];
    if one["playing"] != true { return Ok(None) }
    let text = |key: &str| one[key].as_str().unwrap_or("").to_string();
    Ok(Some(Playing { title: text("title"), artist: text("artist"), album: text("album"), length: one["length"].as_f64().unwrap_or(0.0), by: text("by"), picture: text("picture"), at: one["at"].as_f64(), told: when }))
}

/// Previous, pause and next. `choose` picks who it is for, from what they call themselves
/// and if they are playing.
pub fn press(button: Button, choose: &dyn Fn(&[(String, bool)]) -> Option<usize>) -> Result<()> {
    let open = super::look().open;
    let now = told().map(|t| t.0).unwrap_or_default();
    let all: Vec<(String, bool)> = TELL.iter().filter(|n| open.iter().any(|p| p.exe == **n)).map(|n| (n.to_lowercase(), now[*n]["playing"] == true)).collect();
    let Some(i) = choose(&all).or((!all.is_empty()).then_some(0)) else { return Ok(()) };
    let name = TELL.iter().find(|n| n.to_lowercase() == all[i].0).unwrap();
    let what = match button { Button::Previous => "previous track", Button::Pause => "playpause", Button::Next => "next track", Button::View => return Ok(()) };
    output("/usr/bin/osascript", &["-e", &format!("tell application \"{name}\" to {what}")]);
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fits_another_speed() {
        let mut e = Ear { tap: 0, device: 0, call: null_mut(), heard: Box::default(), rate: 48_000.0, at: 0.0, last: 0.0 };
        let tone = |rate: f64, n: usize| (0..n).map(|i| (i as f64 / rate * 440.0 * std::f64::consts::TAU).sin() as f32).collect::<Vec<_>>();
        let (from, want) = (tone(48_000.0, 48_000), tone(44_100.0, 44_100));
        let got: Vec<f32> = from.chunks(511).flat_map(|c| e.fit(c)).collect();
        assert!((44_098..=44_102).contains(&got.len()), "{}", got.len());
        // One sample late, as it needs the next one.
        let late = 44_100.0 / 48_000.0;
        assert!(got.iter().enumerate().skip(10).take(40_000).all(|(i, v)| (v - ((i as f64 - late) / 44_100.0 * 440.0 * std::f64::consts::TAU).sin() as f32).abs() < 0.01), "{:?} {:?}", &got[10..14], &want[10..14]);
    }

    #[test]
    fn reads_a_picture() {
        assert_eq!(picture("«data tdtaFFD80A»\n"), Some(vec![0xff, 0xd8, 0x0a]));
        assert_eq!((picture("missing value"), picture("«data tdtaZZ»")), (None, None));
    }

    #[test]
    fn asks_who_plays() {
        for p in players().unwrap() { println!("{} {} {}", p.exe, p.process, p.loud) }
    }

    /// Needs something that plays a click twice a second, and permission to hear it:
    /// cargo test hears_a_program -- --ignored
    #[test]
    #[ignore]
    fn hears_a_program() {
        let exe = std::env::var("COMPANION_ONLY").unwrap();
        let p = players().unwrap().into_iter().find(|p| p.exe == exe && p.loud).expect("it plays");
        let (mut ear, mut t, start) = (Ear::open(&p).unwrap(), Tracker::default(), Instant::now());
        while start.elapsed() < Duration::from_secs(14) { ear.hear(&mut t).unwrap(); sleep(Duration::from_millis(10)); }
        println!("{} steps in 14 seconds, at {}", t.steps, ear.rate);
        assert!((1250..1420).contains(&t.steps));
        let every = t.beat().expect("a beat").period;
        assert!([25.0, 50.0, 100.0].iter().any(|p| (every - p).abs() < 1.0), "{every}");
    }
}
