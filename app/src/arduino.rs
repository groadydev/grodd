//! An Arduino Uno R3 or Nano: finding it, drawing for it, and putting the program on it.
//! It has no room to draw Grodd itself, so it only gets the pixels that changed.
use crate::windows::Key;
use crate::{engine::FAREWELL, pico, App, Button};
use scene::{Companion, Frame, Look};
use serde_json::{json, Value};
use std::{fs::{File, OpenOptions}, io::{self, Read, Write}, os::windows::io::AsRawHandle, sync::Arc, thread::sleep, time::{Duration, Instant}};
use windows_sys::Win32::Devices::Communication::{
    EscapeCommFunction, GetCommState, PurgeComm, SetCommState, SetCommTimeouts, CLRDTR, CLRRTS, COMMTIMEOUTS, DCB, PURGE_RXCLEAR, SETDTR, SETRTS,
};

/// Built by tools/arduino.js. The version is the one in its HELLO.
pub const PROGRAM: &[u8] = include_bytes!("../../firmware/grodd-arduino.bin");
pub const VERSION: u16 = 4;
pub const BAUD: u32 = 500_000;
/// How long a read waits for the first byte.
pub const PATIENCE: u32 = 10;
const FRAME: Duration = Duration::from_millis(33);

/// A cable to an Arduino. Reading gives up after PATIENCE milliseconds, with 0 bytes.
pub trait Port: Read + Write {
    /// Restarts it, which also starts the part that accepts new programs.
    fn restart(&mut self);
}

// ------------------------------------------------------------------ the pixels
type Pages = [[u8; 128]; 8];

fn message(kind: u8, column: u8, data: &[u8]) -> Vec<u8> {
    let mut out = vec![0xa5, kind, column, data.len() as u8];
    out.extend(data);
    let sum = out[1..].iter().fold(0u8, |sum, b| (0..8).fold(sum ^ b, |s, _| if s & 0x80 != 0 { s << 1 ^ 7 } else { s << 1 }));
    out.push(sum);
    out
}

/// The messages that turn one picture into the next.
fn changes(old: Option<&Pages>, new: &Pages) -> Vec<u8> {
    let mut out = Vec::new();
    for (p, page) in new.iter().enumerate() {
        let Some(old) = old else { out.extend(message(p as u8, 0, page)); continue };
        let mut x = 0;
        while x < 128 {
            if old[p][x] == page[x] { x += 1; continue }
            // Goes on over short stretches that stayed the same, as a new message costs more.
            let (from, mut end) = (x, x + 1);
            x = end;
            while x < 128 && x - end < 8 {
                if old[p][x] != page[x] { end = x + 1 }
                x += 1;
            }
            out.extend(message(p as u8, from as u8, &page[from..end]));
            x = end;
        }
    }
    out
}

pub struct Link<P> { pub port: P, shown: Option<Pages>, look: Option<Look>, heard: Vec<u8>, silent: u8, pub presses: Vec<Button> }

impl<P: Port> Link<P> {
    pub fn new(port: P) -> Self {
        Link { port, shown: None, look: None, heard: Vec::new(), silent: 0, presses: Vec::new() }
    }

    /// The next line it says, if there is one within this many milliseconds.
    fn line(&mut self, most: u32) -> io::Result<Option<String>> {
        let (mut waited, mut noise) = (0, 0);
        loop {
            if let Some(end) = self.heard.iter().position(|b| *b == b'\n') {
                let line = self.heard.drain(..=end).collect::<Vec<_>>();
                return Ok(Some(String::from_utf8_lossy(&line).trim().into()));
            }
            if self.heard.len() > 64 { self.heard.clear() }
            let mut bytes = [0; 64];
            let n = self.port.read(&mut bytes)?;
            self.heard.extend(&bytes[..n]);
            noise += n;
            if n == 0 { waited += PATIENCE }
            if waited >= most || noise > 4096 { return Ok(None) }
        }
    }

    /// The version of the program on it, or None when that is not Grodd.
    pub fn hello(&mut self) -> io::Result<Option<u16>> {
        // Some restart when the port opens, and take two seconds to get here.
        for _ in 0..12 {
            self.port.write_all(&message(0x30, 0, &[]))?;
            while let Some(line) = self.line(300)? {
                if let Some(version) = line.rsplit_once("grodd ").and_then(|(_, v)| v.parse().ok()) { return Ok(Some(version)) }
            }
        }
        Ok(None)
    }

    /// Shows a picture. The answer is whether there is a display.
    pub fn show(&mut self, frame: &Frame, look: Look) -> io::Result<bool> {
        let pages: Pages = std::array::from_fn(|p| frame.page(p));
        if self.look.map(|l| l.flip) != Some(look.flip) { self.shown = None } // turning needs every pixel again
        let full = self.shown.is_none();
        let mut out = Vec::new();
        if full || self.look != Some(look) {
            out.extend(message(0x10, 0, &[look.brightness, look.flip as u8 | (look.invert as u8) << 1 | (look.off as u8) << 2]));
        }
        out.extend(changes(self.shown.as_ref(), &pages));
        out.extend(message(0x20, 0, &[full as u8]));
        self.port.write_all(&out)?;
        (self.shown, self.look) = (None, Some(look));
        loop {
            match self.line(400)?.as_deref() {
                Some("ok") => { (self.shown, self.silent) = (Some(pages), 0); return Ok(true) }
                Some("lost") => { self.silent = 0; return Ok(true) }
                Some("nodisplay") => { self.silent = 0; return Ok(false) }
                Some(line) => self.presses.extend(Button::named(line)),
                None => {
                    self.silent += 1;
                    if self.silent > 5 { return Err(io::Error::new(io::ErrorKind::TimedOut, "It stopped answering")) }
                    return Ok(true);
                }
            }
        }
    }
}

// ------------------------------------------------------------ a new program
/// Talks to Arduino's own bootloader (STK500, version 1), and reads everything back.
pub fn upload(port: &mut impl Port, program: &[u8], step: impl Fn(usize)) -> Result<(), String> {
    const PAGE: usize = 128;
    fn ask(port: &mut impl Port, what: &[u8], answer: usize) -> Option<Vec<u8>> {
        port.write_all(&[what, &[0x20]].concat()).ok()?;
        let (mut got, mut waited) = (Vec::new(), 0);
        while got.len() < answer + 2 {
            let mut bytes = [0; 64];
            let most = (answer + 2 - got.len()).min(64);
            let n = port.read(&mut bytes[..most]).ok()?;
            got.extend(&bytes[..n]);
            if n == 0 { waited += PATIENCE }
            if waited > 500 { return None }
        }
        (got[0] == 0x14 && got[answer + 1] == 0x10).then(|| got[1..=answer].to_vec())
    }
    port.restart();
    let mut bytes = [0; 64];
    while port.read(&mut bytes).is_ok_and(|n| n > 0) {} // whatever it was saying
    (0..5).find_map(|_| ask(port, &[0x30], 0)).ok_or("The Arduino did not answer. Check that you picked the right port.")?;
    let sign = ask(port, &[0x75], 3).ok_or("The Arduino stopped answering. Try again.")?;
    if sign != [0x1e, 0x95, 0x0f] { return Err("That is not an Uno R3 or a Nano, so nothing was changed.".into()) }
    let lost = "The Arduino stopped answering halfway. Try again.";
    ask(port, &[0x50], 0).ok_or(lost)?;
    let place = |port: &mut _, i: usize| { let word = (i * PAGE / 2) as u16; ask(port, &[0x55, word as u8, (word >> 8) as u8], 0) };
    let pages = program.chunks(PAGE).map(|c| { let mut page = [0xff; PAGE]; page[..c.len()].copy_from_slice(c); page }).collect::<Vec<_>>();
    for (i, page) in pages.iter().enumerate() {
        place(port, i).ok_or(lost)?;
        ask(port, &[&[0x64, 0, PAGE as u8, b'F'], &page[..]].concat(), 0).ok_or(lost)?;
        step((i + 1) * 50 / pages.len());
    }
    for (i, page) in pages.iter().enumerate() {
        place(port, i).ok_or(lost)?;
        let there = ask(port, &[0x74, 0, PAGE as u8, b'F'], PAGE).ok_or(lost)?;
        if there != page { return Err("The program did not arrive in one piece. Try again.".into()) }
        step(50 + (i + 1) * 50 / pages.len());
    }
    ask(port, &[0x51], 0); // starts the program
    Ok(())
}

/// Clears the 1 KB that programs save things in (EEPROM), which the bootloader cannot
/// reach. It takes three and a half seconds. In words:
///   ldi r16,0xff; clr r24; clr r25; next: sbic EECR,EEPE; rjmp next; out EEARH,r25;
///   out EEARL,r24; out EEDR,r16; sbi EECR,EEMPE; sbi EECR,EEPE; adiw r24,1; cpi r25,4;
///   brne next; end: rjmp end
const CLEAR: [u8; 28] = [
    0x0f, 0xef, 0x88, 0x27, 0x99, 0x27, 0xf9, 0x99, 0xfe, 0xcf, 0x92, 0xbd, 0x81, 0xbd,
    0x00, 0xbd, 0xfa, 0x9a, 0xf9, 0x9a, 0x01, 0x96, 0x94, 0x30, 0xb1, 0xf7, 0xff, 0xcf,
];

/// Empties all of its memory but the bootloader, which is what accepts new programs.
/// The older one, at the slower speed, is 2 KB and the newer one half a KB.
pub fn wipe(port: &mut impl Port, baud: u32, step: impl Fn(usize)) -> Result<(), String> {
    upload(port, &CLEAR, |_| ())?;
    let mut bytes = [0; 64];
    for _ in 0..5000 / PATIENCE { let _ = port.read(&mut bytes); }
    upload(port, &vec![0xff; if baud == 115_200 { 0x7e00 } else { 0x7800 }], step)
}

// ----------------------------------------------------------------- the cable
struct Cable(File);

impl Cable {
    fn open(port: &str, baud: u32) -> io::Result<Cable> {
        let file = OpenOptions::new().read(true).write(true).open(format!(r"\\.\{port}"))?;
        let h = file.as_raw_handle();
        // Reads return what is there, or wait up to PATIENCE for the first byte.
        let limits = COMMTIMEOUTS { ReadIntervalTimeout: u32::MAX, ReadTotalTimeoutMultiplier: u32::MAX, ReadTotalTimeoutConstant: PATIENCE, WriteTotalTimeoutConstant: 500, ..Default::default() };
        let mut set: DCB = unsafe { std::mem::zeroed() };
        set.DCBlength = size_of::<DCB>() as u32;
        let good = unsafe {
            GetCommState(h, &mut set) != 0 && {
                // Plain bytes, with DTR and RTS let go: pulling them restarts it.
                (set.BaudRate, set.ByteSize, set.Parity, set.StopBits, set._bitfield) = (baud, 8, 0, 0, 1);
                SetCommState(h, &set) != 0 && SetCommTimeouts(h, &limits) != 0
            }
        };
        if !good { return Err(io::Error::last_os_error()) }
        unsafe { PurgeComm(h, PURGE_RXCLEAR) };
        Ok(Cable(file))
    }
}
impl Read for Cable {
    fn read(&mut self, to: &mut [u8]) -> io::Result<usize> { self.0.read(to) }
}
impl Write for Cable {
    fn write(&mut self, from: &[u8]) -> io::Result<usize> { self.0.write(from) }
    fn flush(&mut self) -> io::Result<()> { Ok(()) }
}
impl Port for Cable {
    fn restart(&mut self) {
        let pull = |lines: [u32; 2]| for l in lines { unsafe { EscapeCommFunction(self.0.as_raw_handle(), l) }; };
        pull([CLRDTR, CLRRTS]);
        sleep(Duration::from_millis(250));
        pull([SETDTR, SETRTS]);
        sleep(Duration::from_millis(100));
    }
}

/// Ports that could be an Arduino, with the name of the chip that makes them. A Nano,
/// or a copy of an Uno, has a chip that other things use too, so you pick the port.
fn ports() -> Vec<(String, &'static str)> {
    let there = Key::machine(r"HARDWARE\DEVICEMAP\SERIALCOMM").map_or(Vec::new(), |k| k.texts());
    let mut out = Vec::new();
    if there.is_empty() { return out }
    for bus in ["USB", "FTDIBUS"] {
        let root = format!(r"SYSTEM\CurrentControlSet\Enum\{bus}");
        for device in Key::machine(&root).map_or(Vec::new(), |k| k.names()) {
            let id = device.to_uppercase();
            let Some((_, name)) = [("VID_2341", "Arduino"), ("VID_2A03", "Arduino"), ("VID_1A86", "CH340"), ("VID_0403", "FTDI"), ("VID_10C4", "CP210x")].into_iter().find(|(v, _)| id.starts_with(v)) else { continue };
            for one in Key::machine(&format!(r"{root}\{device}")).map_or(Vec::new(), |k| k.names()) {
                let port = Key::machine(&format!(r"{root}\{device}\{one}\Device Parameters")).and_then(|k| k.text("PortName"));
                if let Some(port) = port.filter(|p| there.contains(p)) { out.push((port, name)) }
            }
        }
    }
    out.sort();
    out.dedup();
    out
}

// ------------------------------------------------------------------- the app
#[derive(Default)]
pub struct Arduino { connected: bool, version: u16, display: bool, error: Option<String>, installing: Option<String>, wiping: bool }

impl Arduino {
    pub fn status(&self) -> Value {
        json!({
            "ports": ports().iter().map(|(port, name)| json!({"port": port, "name": name})).collect::<Vec<_>>(),
            "connected": self.connected, "version": self.version, "outdated": self.connected && self.version < VERSION,
            "display": self.display, "error": self.error, "installing": self.installing, "wiping": self.wiping,
        })
    }
    fn wanted(&self) -> bool { self.installing.as_deref() == Some("waiting") }
    fn leaving(&self) -> bool { self.installing.as_deref() == Some("goodbye") }

    /// What to do with the Arduino that is connected. It waves before it is wiped, for
    /// which `waved` tells how long it has been doing so.
    fn step(&mut self, waved: Option<f64>, moved: bool) -> Step {
        if moved { return Step::Go }
        if self.leaving() {
            if waved.is_some_and(|w| w < FAREWELL) { return Step::Stay }
            self.installing = Some("waiting".into());
            return Step::Dark;
        }
        match (self.wanted(), self.wiping) {
            (false, _) => Step::Stay,
            (true, false) => Step::Go,
            (true, true) if self.display => { self.installing = Some("goodbye".into()); Step::Wave }
            (true, true) => Step::Dark,
        }
    }
}

#[derive(PartialEq, Debug)]
enum Step { Stay, Wave, /** Let go of the port. */ Go, /** The same, with the display off. */ Dark }

fn chosen(app: &App) -> String {
    app.settings().get("arduino.port").as_str().unwrap_or("").into()
}

fn plain(error: io::Error, port: &str) -> String {
    match error.raw_os_error() {
        Some(5 | 32) => format!("Another program is using {port}. Close it, the Arduino IDE for example."),
        Some(2) => format!("Nothing is plugged in on {port}."),
        _ => error.to_string(),
    }
}

/// Asks for the program to be put on the Arduino, or for everything on it to be wiped.
/// The thread below does it, as it has the port.
pub fn install(app: &App, wiping: bool) {
    let mut a = app.arduino.lock().unwrap();
    if a.installing.as_deref().is_none_or(|i| i != "waiting" && i != "goodbye" && !i.starts_with("copying")) { (a.installing, a.wiping) = (Some("waiting".into()), wiping) }
}

/// Keeps the Arduino up to date for as long as the app runs.
pub fn run(app: Arc<App>) {
    loop {
        let port = chosen(&app);
        if app.arduino.lock().unwrap().wanted() {
            let wiping = app.arduino.lock().unwrap().wiping;
            let end = put_on(&app, &port, wiping);
            app.arduino.lock().unwrap().installing = Some(end.err().unwrap_or("done".into()));
        }
        let there = !port.is_empty() && ports().iter().any(|(p, _)| *p == port);
        let error = if there { follow(&app, &port).err().map(|e| plain(e, &port)) } else { None };
        let failed = error.is_some();
        {
            let mut a = app.arduino.lock().unwrap();
            (a.connected, a.error) = (false, error);
            if a.leaving() { a.installing = Some("The Arduino stopped answering, so nothing was wiped. Try again.".into()) }
        }
        // Not too eager with a port that does not answer.
        for _ in 0..if failed { 10 } else { 2 } {
            if app.arduino.lock().unwrap().wanted() || chosen(&app) != port { break }
            sleep(Duration::from_millis(500));
        }
    }
}

fn put_on(app: &App, port: &str, wiping: bool) -> Result<(), String> {
    if port.is_empty() { return Err("Pick the port first.".into()) }
    let mut last = String::new();
    // Older Nanos, and most copies, listen at the slower speed.
    for baud in [115_200, 57_600, 115_200] {
        let mut cable = Cable::open(port, baud).map_err(|e| plain(e, port))?;
        let started = std::cell::Cell::new(false);
        let step = |n| {
            started.set(true);
            app.arduino.lock().unwrap().installing = Some(format!("copying {n}"));
        };
        match if wiping { wipe(&mut cable, baud, step) } else { upload(&mut cable, PROGRAM, step) } {
            Ok(()) => return Ok(()),
            Err(e) => last = e,
        }
        if started.get() || last.starts_with("That is not") { break }
    }
    Err(last)
}

fn follow(app: &App, port: &str) -> io::Result<()> {
    let mut link = Link::new(Cable::open(port, BAUD)?);
    let Some(version) = link.hello()? else { return Err(io::Error::other("Grodd is not on it yet. Press Install.")) };
    {
        let mut a = app.arduino.lock().unwrap();
        (a.connected, a.version, a.display, a.error) = (true, version, true, None);
    }
    let now = || (app.now() * 1000.0) as i64;
    let (mut companion, mut told, mut next) = (Companion::new(now()), None::<(String, Instant)>, Instant::now());
    let (mut looked, mut waving) = (Instant::now(), None::<Instant>);
    loop {
        // The same messages as the Pico gets, only read here.
        let lines = pico::lines(&app.state.lock().unwrap(), app.now(), u16::MAX);
        if told.as_ref().is_none_or(|(l, at)| *l != lines || at.elapsed().as_millis() > 900) {
            for line in lines.lines() { companion.hear(line.as_bytes(), now()) }
            told = Some((lines, Instant::now()));
        }
        let random = std::time::UNIX_EPOCH.elapsed().map_or(0, |t| t.subsec_micros());
        let display = link.show(&companion.show(now(), random), companion.look(now()))?;
        for button in link.presses.drain(..) { app.press(button) }
        if looked.elapsed().as_millis() > 200 {
            looked = Instant::now();
            let mut a = app.arduino.lock().unwrap();
            a.display = display;
            let step = a.step(waving.map(|w| w.elapsed().as_secs_f64()), chosen(app) != port);
            drop(a);
            match step {
                Step::Stay => {}
                Step::Wave => { app.farewell(); waving = Some(Instant::now()) }
                Step::Go => return Ok(()),
                Step::Dark => { // an empty Arduino cannot turn its display off anymore
                    link.show(&companion.show(now(), 0), Look { off: true, ..companion.look(now()) })?;
                    return Ok(());
                }
            }
        }
        next = (next + if display { FRAME } else { FRAME * 15 }).max(Instant::now());
        sleep(next - Instant::now());
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::uno::Uno;

    const LOOK: Look = Look { brightness: 200, flip: false, invert: false, off: false };

    fn picture(lines: &str, c: &mut Companion, now: i64) -> Frame {
        for l in lines.lines() { c.hear(l.as_bytes(), now) }
        c.show(now, 7)
    }
    fn same(link: &Link<Uno>, f: &Frame) -> bool {
        (0..8).all(|p| link.port.screen.pixels[p] == f.page(p))
    }
    fn uno() -> Link<Uno> {
        let mut link = Link::new(Uno::with(PROGRAM, BAUD));
        assert_eq!(link.hello().unwrap(), Some(VERSION), "says hello");
        link
    }

    #[test]
    fn waves_before_it_is_wiped() {
        let ask = |wiping, display| Arduino { display, wiping, installing: Some("waiting".into()), ..Arduino::default() };
        let mut a = ask(true, true);
        assert_eq!([a.step(None, false), a.step(Some(1.0), false), a.step(Some(FAREWELL), false)], [Step::Wave, Step::Stay, Step::Dark]);
        assert!(a.wanted(), "and then it is wiped");
        let mut a = ask(true, true);
        assert_eq!([a.step(None, false), a.step(Some(1.0), true)], [Step::Wave, Step::Go]);
        assert!(a.leaving() && !a.wanted(), "another port, so nothing is wiped");
        assert_eq!([ask(true, false).step(None, false), ask(false, true).step(None, false), Arduino::default().step(None, false)], [Step::Dark, Step::Go, Step::Stay]);
    }

    #[test]
    fn only_sends_what_changed() {
        let old = [[0; 128]; 8];
        let mut new = old;
        assert!(changes(Some(&old), &new).is_empty());
        (new[2][5], new[2][9], new[2][127], new[7][0]) = (1, 2, 3, 4);
        let want = [message(2, 5, &[1, 0, 0, 0, 2]), message(2, 127, &[3]), message(7, 0, &[4])].concat();
        assert_eq!(changes(Some(&old), &new), want);
        assert_eq!(changes(None, &new).len(), 8 * 133);
    }

    #[test]
    fn an_uno_shows_the_same_picture() {
        let (mut link, mut c) = (uno(), Companion::new(0));
        let info = "look\t200\t0\t0\t0\t1\ninfo\t13:05\tTue 22 Dec\t-3\tsnow\t24:10\t40\t1/4\tTime for a stretch?\nbeat\t100\t500\t1\tyeezus\nsong\tA long song title to scroll\tSomeone\t5000\t9000\t0\ncover\t0\t0123456789a55555555555aaaaaaaaaaa\n";
        let (mut now, mut slowest) = (0, 0.0f64);
        for scene in ["calm", "music", "player", "clock", "gta", "weather", "minecraft", "keyboard", "sad", "goodbye"] {
            for i in 0..45 {
                now += 33;
                let f = picture(&if i == 0 { format!("{info}companion\t{scene}\t3\t0\t4\tA job") } else { String::new() }, &mut c, now);
                let start = link.port.seconds();
                assert!(link.show(&f, LOOK).unwrap());
                slowest = slowest.max(link.port.seconds() - start);
                if link.shown.is_none() { link.show(&f, LOOK).unwrap(); } // the very first one
                assert!(same(&link, &f), "{scene} {i}");
            }
        }
        for theme in scene::themes::Theme::names() {
            for scene in ["calm", "music", "clock"] {
                for i in 0..12 {
                    now += 33;
                    let f = picture(&if i == 0 { format!("theme\t{theme}\ncompanion\t{scene}\t-\t0\t-\t") } else { String::new() }, &mut c, now);
                    let start = link.port.seconds();
                    assert!(link.show(&f, LOOK).unwrap());
                    slowest = slowest.max(link.port.seconds() - start);
                    assert!(same(&link, &f), "{theme} {scene} {i}");
                }
            }
        }
        for air in scene::themes::Air::names() {
            for scene in ["calm", "music", "clock"] {
                for i in 0..12 {
                    now += 330; // a while apart, for the lightning
                    let f = picture(&if i == 0 { format!("theme\t\t{air}\ncompanion\t{scene}\t-\t0\t-\t") } else { String::new() }, &mut c, now);
                    link.show(&f, LOOK).unwrap();
                    now += 33;
                    let f = picture("", &mut c, now);
                    let start = link.port.seconds();
                    assert!(link.show(&f, LOOK).unwrap());
                    slowest = slowest.max(link.port.seconds() - start);
                    assert!(same(&link, &f), "{air} {scene} {i}");
                }
            }
        }
        assert_eq!(link.port.lost, 0, "no byte is missed");
        println!("slowest picture: {:.0} ms", slowest * 1000.0);
        assert!(slowest < 0.045, "{slowest}");
        let s = &link.port.screen;
        assert!(s.on && !s.inverse && !s.turned && s.contrast == 200);
        // Upside down, inverted and off.
        let f = c.show(now, 7);
        link.show(&f, Look { brightness: 9, flip: true, invert: true, off: true }).unwrap();
        let s = &link.port.screen;
        assert!(!s.on && s.inverse && s.turned && s.contrast == 9 && same(&link, &f));
        link.show(&f, LOOK).unwrap();
        assert!(link.port.screen.on && !link.port.screen.turned);
    }

    #[test]
    fn gets_over_trouble() {
        let (mut link, mut c) = (uno(), Companion::new(0));
        let f = picture("companion\tclock\t-\t0\t-\t", &mut c, 5000);
        let settle = |link: &mut Link<Uno>, why: &str| {
            for _ in 0..4 { link.show(&f, LOOK).unwrap(); }
            assert!(same(link, &f) && link.port.screen.on, "{why}");
        };
        settle(&mut link, "at first");
        link.port.unplug(true);
        link.show(&c.show(6000, 1), LOOK).unwrap();
        assert!(!link.show(&c.show(6500, 1), LOOK).unwrap(), "notices a loose display");
        link.port.unplug(false);
        settle(&mut link, "after a loose wire");
        link.port.write_all(&[0xa5, 3, 0, 128, 1, 2, 3, 0xff, 0xa5, 0xa5]).unwrap();
        link.port.wait(0.1);
        settle(&mut link, "after noise");
        let mut broken = message(3, 0, &[0x55; 128]);
        broken[40] ^= 4;
        link.port.write_all(&broken).unwrap();
        settle(&mut link, "ignores a message that was damaged");
        link.port.restart();
        for _ in 0..4 { let _ = link.show(&f, LOOK); }
        link.port.wait(1.0);
        settle(&mut link, "after a restart");
    }

    #[test]
    fn has_buttons_and_sleeps_alone() {
        let (mut link, mut c) = (uno(), Companion::new(0));
        let f = c.show(9000, 7);
        for _ in 0..3 { link.show(&f, LOOK).unwrap(); }
        assert_eq!(link.presses, []);
        for held in [1, 1, 2, 4, 8, 0b1010] {
            link.port.buttons = held;
            link.port.wait(0.2);
            link.port.buttons = 0;
            link.port.wait(0.2);
        }
        link.show(&f, LOOK).unwrap();
        use Button::*;
        assert_eq!(link.presses, [View, View, Previous, Pause, Next, Previous, Next]);
        link.port.haste = 40; // makes its clock run faster, not itself
        link.port.wait(8.0);
        assert!(same(&link, &f), "waits a bit first");
        link.port.wait(4.0);
        let nap = link.port.screen.pixels;
        assert!(nap != std::array::from_fn(|p| f.page(p)) && link.port.screen.on, "falls asleep");
        link.port.wait(1.2);
        assert!(nap != link.port.screen.pixels, "and breathes");
        link.port.wait(620.0);
        assert!(!link.port.screen.on, "goes dark in the end");
        link.port.haste = 1;
        for _ in 0..4 { link.show(&f, LOOK).unwrap(); }
        assert!(same(&link, &f) && link.port.screen.on, "and wakes up again");
    }

    #[test]
    fn sleeps_without_a_pc() {
        let mut uno = Uno::with(PROGRAM, BAUD);
        uno.wait(4.0);
        assert!(!uno.screen.on, "gives the PC a moment");
        uno.wait(2.0);
        assert!(uno.screen.on && uno.screen.pixels.iter().flatten().any(|b| *b != 0));
    }

    // ------------------------------------------------------------- its games
    const SCREEN: u8 = 1;
    const LEFT: u8 = 2;
    const PAUSE: u8 = 4;
    const RIGHT: u8 = 8;

    fn lit(u: &Uno, x: usize, y: usize) -> bool { u.screen.pixels[y / 8][x] >> (y % 8) & 1 == 1 }
    fn tap(u: &mut Uno, key: u8) {
        u.buttons = key;
        u.wait(0.1);
        u.buttons = 0;
        u.wait(0.15);
    }
    /// Saves what is on the display, for a look at it, when GRODD_SHOTS names a folder.
    fn shot(u: &Uno, name: &str) {
        let Ok(folder) = std::env::var("GRODD_SHOTS") else { return };
        let mut out = b"P5 128 64 255\n".to_vec();
        for y in 0..64 { for x in 0..128 { out.push(lit(u, x, y) as u8 * 255) } }
        std::fs::write(format!("{folder}/{name}.pgm"), out).unwrap();
    }
    fn alone() -> Uno {
        let mut u = Uno::with(PROGRAM, BAUD);
        u.wait(6.0);
        u
    }
    /// What it saved as the best of Breakout and of the run.
    fn best(u: &Uno) -> [u16; 2] {
        assert_eq!(u.eeprom[..2], [0x30, 0x47], "saved something");
        [2, 4].map(|i| u16::from_le_bytes([u.eeprom[i], u.eeprom[i + 1]]))
    }
    fn paddle(u: &Uno) -> usize { (0..128).find(|x| lit(u, *x, 63) && lit(u, x + 9, 63)).unwrap() }
    /// The ball, once it is below the bricks.
    fn ball(u: &Uno) -> Option<(f64, f64)> {
        (33..59).rev().find_map(|y| (0..126).find(|x| (0..9).all(|i| lit(u, x + i % 3, y + i / 3))).map(|x| (x as f64, y as f64)))
    }
    fn over(u: &Uno) -> bool { (0..70).all(|x| lit(u, 34 + x, 15) && lit(u, 34 + x, 48)) }
    fn cursor(u: &Uno) -> usize { if lit(u, 50, 23) && lit(u, 52, 24) { 1 } else if lit(u, 50, 36) && lit(u, 52, 37) { 2 } else { 0 } }
    /// Jumps over, or ducks under, whatever comes. The answer is how long that went well.
    fn run(u: &mut Uno, most: f64, name: &str) -> f64 {
        let start = u.seconds();
        let mut shots = 0;
        while u.seconds() - start < most {
            u.wait(0.02);
            if over(u) { break }
            // How far off the nearest one is, by its lowest and its middle rows.
            let near = |rows: std::ops::Range<usize>| (24..100).find(|x| rows.clone().any(|y| lit(u, *x, y)));
            let speed = 52 + ((u.seconds() - start) / 1.28) as usize;
            u.buttons = if near(47..57).is_some_and(|x| x < 24 + speed / 5) { PAUSE } else { 0 };
            if (u.seconds() - start) as usize / 5 > shots { shots += 1; shot(u, &format!("{name}{shots}")) }
        }
        u.buttons = 0;
        u.seconds() - start
    }

    #[test]
    fn opens_the_games() {
        let mut u = alone();
        let nap = u.screen.pixels;
        tap(&mut u, RIGHT);
        shot(&u, "menu");
        assert!(nap != u.screen.pixels && cursor(&u) == 1, "the menu, at Breakout");
        tap(&mut u, SCREEN);
        assert!(cursor(&u) == 2, "one press is one step");
        tap(&mut u, LEFT);
        tap(&mut u, PAUSE);
        shot(&u, "breakout");
        assert!(lit(&u, 0, 12) && lit(&u, 64, 62), "bricks and a paddle");
        u.buttons = SCREEN;
        u.wait(1.2);
        assert!(cursor(&u) == 1, "holding it goes back");
        u.wait(1.0);
        assert!(cursor(&u) == 1, "and does no more than that");
        u.buttons = 0;
        u.wait(0.1);
        // With one button: press for the other game, hold for the one that was picked.
        u.buttons = SCREEN;
        u.wait(1.2);
        u.buttons = 0;
        assert!(lit(&u, 0, 12), "Breakout again");
        u.buttons = SCREEN;
        u.wait(1.2);
        u.buttons = 0;
        u.haste = 40;
        u.wait(63.0);
        assert!(cursor(&u) == 0 && u.screen.on, "an untouched menu goes back to sleep");
        u.wait(12.0);
        u.wait(560.0);
        assert!(!u.screen.on, "dark in the end");
        u.haste = 1;
        tap(&mut u, SCREEN);
        assert!(u.screen.on && cursor(&u) > 0, "a button wakes it");
    }

    #[test]
    fn plays_breakout() {
        let mut u = alone();
        tap(&mut u, RIGHT);
        tap(&mut u, PAUSE);
        assert_eq!(paddle(&u), 52);
        for (key, end) in [(LEFT, 0), (RIGHT, 104)] {
            u.buttons = key;
            u.wait(1.5);
            assert_eq!(paddle(&u), end, "all the way to the side");
        }
        u.buttons = 0;
        // Without anyone at the paddle it is soon over.
        for _ in 0..3 { u.wait(0.2); tap(&mut u, PAUSE); u.buttons = LEFT; u.wait(6.0); u.buttons = 0; }
        shot(&u, "breakout-over");
        assert!(over(&u), "game over");
        let first = best(&u)[0];
        assert!((1..40).contains(&first), "{first}");
        // And with someone who follows the ball, it goes a lot better.
        tap(&mut u, PAUSE);
        tap(&mut u, PAUSE);
        let (start, mut shots, mut way, mut want, mut hits) = (u.seconds(), 0, Vec::<(f64, f64)>::new(), 53.0f64, 0);
        while u.seconds() - start < 150.0 && !over(&u) {
            u.wait(0.03);
            match (ball(&u), way.last().copied()) {
                (Some(b), Some(last)) if b == last => if b.1 == 58.0 { tap(&mut u, SCREEN); way.clear() }, // the next one
                (Some(b), last) => {
                    // The way it goes, for as long as that is one straight line down.
                    if last.is_none_or(|l| b.1 < l.1 || (b.0 - l.0) * (l.0 - way[0].0) < 0.0) { hits += (way.len() > 3) as usize; way.clear() }
                    way.push(b);
                    let (x, y) = way[0];
                    if last.is_some_and(|l| b.1 < l.1) { want = b.0 - 11.0 } // stays close
                    if b.1 - y > 3.0 {
                        // Where it lands, by way of the walls. Off the middle, for other angles.
                        let land = (x + (b.0 - x) / (b.1 - y) * (58.0 - y)).rem_euclid(250.0);
                        want = if land > 125.0 { 250.0 - land } else { land } + 1.0 - [6.0, 17.0, 9.0, 14.0][hits / 5 % 4];
                    }
                }
                _ => way.clear(),
            }
            // Small steps are short presses.
            let off = want.clamp(0.0, 104.0) - paddle(&u) as f64;
            u.buttons = if off.abs() < 3.0 { 0 } else if off > 0.0 { RIGHT } else { LEFT };
            if off.abs() < 9.0 { u.wait(0.03); u.buttons = 0 }
            if (u.seconds() - start) as usize / 10 > shots { shots += 1; shot(&u, &format!("breakout{shots}")) }
        }
        println!("Breakout went on for {:.0} s", u.seconds() - start);
        u.buttons = SCREEN;
        u.wait(1.2);
        u.buttons = 0;
        let second = best(&u)[0];
        println!("alone {first}, with a player {second}");
        assert!(second > 100, "past the first level: {second}");
        u.restart();
        u.wait(6.0);
        assert_eq!(best(&u)[0], second, "still there without power");
    }

    #[test]
    fn plays_the_run() {
        let mut u = alone();
        tap(&mut u, RIGHT);
        tap(&mut u, NEXT_GAME);
        tap(&mut u, PAUSE);
        u.buttons = LEFT;
        u.wait(0.2);
        shot(&u, "duck");
        assert!((8..24).all(|x| (40..49).all(|y| !lit(&u, x, y))) && lit(&u, 16, 51), "ducks");
        u.buttons = 0;
        u.wait(0.1);
        assert!(lit(&u, 14, 45), "and gets up");
        let mut far = 0.0f64;
        u.wait(8.0);
        shot(&u, "run-over");
        assert!(over(&u), "bumps into something without a jump");
        let first = best(&u)[1];
        assert!((10..80).contains(&first), "{first}");
        for i in 0..4 {
            tap(&mut u, PAUSE);
            far = far.max(run(&mut u, 90.0, &format!("run{i}-")));
            shot(&u, &format!("run{i}-end"));
            u.wait(1.0);
        }
        println!("ran for {far:.0} s, best {:?}", best(&u));
        assert!(far > 30.0, "it can be done: {far}");
        assert!(best(&u)[1] > first);
    }
    const NEXT_GAME: u8 = RIGHT;

    #[test]
    fn a_pc_ends_the_game() {
        for game in 0..2 {
            let mut u = alone();
            tap(&mut u, RIGHT);
            if game == 1 { tap(&mut u, NEXT_GAME) }
            tap(&mut u, PAUSE);
            tap(&mut u, PAUSE);
            let mut frames = 0;
            let mut last = u.screen.pixels;
            for _ in 0..200 { u.wait(0.005); if last != u.screen.pixels { frames += 1; last = u.screen.pixels } }
            println!("game {game}: the display changed in {frames} of 200 looks a second");
            let (mut link, mut c) = (Link::new(u), Companion::new(0));
            assert_eq!(link.hello().unwrap(), Some(VERSION), "answers in the middle of a game");
            let f = picture("companion\tclock\t-\t0\t-\t", &mut c, 5000);
            for _ in 0..4 { link.show(&f, LOOK).unwrap(); }
            assert!(same(&link, &f) && link.port.screen.on);
            link.port.buttons = PAUSE;
            link.port.wait(0.2);
            link.port.buttons = 0;
            link.show(&f, LOOK).unwrap();
            assert!(same(&link, &f) && link.presses == [Button::Pause], "the buttons are for the PC again");
            assert_eq!(link.port.lost, 0);
        }
    }

    /// Needs the folder with Arduino's own bootloaders, from its arduino:avr boards.
    #[test]
    #[ignore]
    fn installs_with_the_real_bootloaders() {
        let folder = std::env::var("ARDUINO_BOOTLOADERS").expect("ARDUINO_BOOTLOADERS");
        for (file, start, baud) in [("optiboot/optiboot_atmega328.hex", 0x7e00, 115_200), ("atmega/ATmegaBOOT_168_atmega328.hex", 0x7800, 57_600)] {
            let hex = std::fs::read_to_string(format!("{folder}/{file}")).unwrap();
            let mut uno = Uno::with_bootloader(&hex, start, baud);
            let done = std::cell::Cell::new(0);
            assert_eq!(upload(&mut uno, PROGRAM, |n| done.set(n)), Ok(()), "{file}");
            assert_eq!(done.get(), 100);
            assert_eq!(&uno.flash[..PROGRAM.len()], PROGRAM);
            uno.baud = BAUD;
            uno.wait(0.5);
            let mut link = Link::new(uno);
            assert_eq!(link.hello().unwrap(), Some(VERSION), "{file}: it runs");
            // And wiped again, with all that was on it before. Only the bootloader stays.
            let mut uno = link.port;
            (uno.baud, uno.eeprom) = (baud, vec![0x42; 1024]);
            uno.flash[PROGRAM.len()..start].fill(0x42);
            let boot = uno.flash[start..].to_vec();
            assert_eq!(wipe(&mut uno, baud, |n| done.set(n)), Ok(()), "{file}");
            assert_eq!(done.get(), 100);
            assert!(uno.flash[..start].iter().all(|b| *b == 0xff) && uno.flash[start..] == boot, "{file}");
            assert!(uno.eeprom.iter().all(|b| *b == 0xff), "{file}: what it saved");
            uno.wait(1.0);
            assert_eq!(upload(&mut uno, PROGRAM, |_| ()), Ok(()), "{file}: it can be used again");
            uno.baud = BAUD;
            uno.wait(0.5);
            assert_eq!(Link::new(uno).hello().unwrap(), Some(VERSION));
            // At the wrong speed it only says so.
            let mut wrong = Uno::with_bootloader(&hex, start, baud);
            wrong.baud = 172_800 - baud;
            assert!(upload(&mut wrong, PROGRAM, |_| ()).unwrap_err().contains("did not answer"));
        }
    }
}
