//! The Pico: finding it, telling it what to show, and updating its firmware.
use crate::engine::{State, FAREWELL};
use crate::windows::{drive_named, Key};
use crate::{App, Button};
use serde_json::{json, Value};
use std::{fs::{self, File, OpenOptions}, io::{self, Read, Write}, os::windows::io::AsRawHandle, path::Path, sync::Arc, thread::sleep, time::{Duration, Instant}};
use windows_sys::Win32::Devices::Communication::{PurgeComm, SetCommTimeouts, COMMTIMEOUTS, PURGE_RXCLEAR};

// The IDs, serial number and version set in firmware/pico/src/main.rs.
const DEVICE: &str = r"SYSTEM\CurrentControlSet\Enum\USB\VID_16C0&PID_27DD";
const SERIALS: [&str; 2] = ["GRODD", "DESKTOPCOMPANION"]; // the second one up to firmware 2.20
const FIRMWARE: u16 = 0x0240;
const IMAGE: &[u8] = include_bytes!("../../firmware/grodd.uf2");

/// What to send. firmware/scene/src/companion.rs reads it.
pub fn lines(s: &State, now: f64, version: u16) -> String {
    let (look, talk, i) = (&s.look, &s.talk, &s.info);
    let known = |n: Option<u8>| n.map_or("-".into(), |n| n.to_string());
    let (soon, period) = s.beat.map_or((0, 0), |(at, every)| (((at - now).rem_euclid(every) * 1000.0) as i64, (every * 1000.0).round() as i64));
    let scene = match &*s.scene { // what older firmware does not know yet
        "goodbye" if version < 0x0235 => "sad",
        "batman" | "fortnite" if version < 0x0240 => "controller",
        "pc" if version < 0x0239 => "clock",
        "notice" if version < 0x0239 => "message",
        "call" if version < 0x0239 => "calm",
        "player" if version < 0x0232 && version >= 0x0220 => "music",
        "music" | "player" if version < 0x0220 => "happy",
        "controller" | "keyboard" if version < 0x0220 => "focused",
        scene => scene,
    };
    let mut song = if version >= 0x0234 { format!("theme\t{}\t{}\n", s.theme, s.air) } else { String::new() };
    if version >= 0x0239 {
        let known = |n: Option<i32>| n.map_or("-".into(), |n| n.to_string());
        if let Some(p) = &s.pc { song += &format!("pc\t{}\t{}\t{}\t{}\t{}\t{}\n", p.cpu, known(p.cpu_temp), known(p.gpu), known(p.gpu_temp), p.memory, known(p.fps)) }
        song += &format!("call\t{}\ncraft\t{}\t{}\t{}\nnotice\t{}\n", s.call, known(s.health.map(i32::from)), s.night as u8, s.creeper as u8, s.notice);
    }
    if version >= 0x0232 {
        if let Some(p) = &s.song {
            song += &format!("song\t{}\t{}\t{}\t{}\t{}\n", p.song.title, p.song.artist, (p.at(now) * 1000.0) as i64, (p.song.length * 1000.0) as i64, p.held.is_some() as u8);
        } else { song += "song\t\t\t0\t0\t1\n" }
        if scene == "player" { // in parts, as a line has to fit in 192 letters
            match s.song.as_ref().and_then(|p| p.song.cover) {
                Some(cover) => for (rows, i) in cover.chunks(11).zip(0..) {
                    song += &format!("cover\t{}\t{}\n", i * 11, rows.iter().map(|r| format!("{r:011x}")).collect::<String>());
                },
                None => song += "cover\t0\t\n",
            }
        }
    }
    let text = format!(
        "look\t{}\t{}\t{}\t{}\t{}\ntalk\t{}\t{}\t{}\ninfo\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\nbeat\t{}\t{}{}\n{}companion\t{}\t{}\t{}\t{}\t{}\n",
        look.brightness, look.flip as u8, look.invert as u8, look.off as u8, s.announce as u8,
        talk.every, talk.who, talk.say, i.time, i.date, i.temp, i.sky, i.left, i.done, i.round, if s.scene == "notice" && version < 0x0239 { &s.notice } else { &i.note },
        soon, period, if s.dress.is_empty() { String::new() } else { format!("\t1\t{}", if version < 0x0232 { s.dress.replace("throne", "kanye") } else { s.dress.clone() }) }, song, scene, known(s.wanted), s.dead as u8, known(s.profile), s.mission.as_deref().unwrap_or("").get(..96).unwrap_or(s.mission.as_deref().unwrap_or("")),
    );
    text.chars().map(|c| if c.is_ascii() { c } else { '?' }).collect()
}

#[derive(Default)]
pub struct Pico { port: Option<String>, version: u16, error: Option<String>, installing: Option<String>, wiping: bool }

impl Pico {
    pub fn status(&self) -> Value {
        json!({
            "connected": self.port.is_some(), "port": self.port, "error": self.error, "drive": drive(),
            "version": format!("{}.{:02x}", self.version >> 8, self.version & 255),
            "outdated": self.port.is_some() && self.version < FIRMWARE, "installing": self.installing, "wiping": self.wiping,
        })
    }
}

/// The port and firmware version of a companion that is plugged in.
fn find() -> Option<(String, u16)> {
    SERIALS.iter().find_map(|s| plugged_in(&format!(r"{DEVICE}\{s}")))
}
fn plugged_in(device: &str) -> Option<(String, u16)> {
    let ids = Key::machine(device)?.text("HardwareID")?;
    let port = Key::machine(&format!(r"{device}\Device Parameters"))?.text("PortName")?;
    let version = ids.lines().find_map(|l| u16::from_str_radix(l.split_once("REV_")?.1.get(..4)?, 16).ok()).unwrap_or(0);
    Key::machine(r"HARDWARE\DEVICEMAP\SERIALCOMM")?.texts().contains(&port).then_some((port, version))
}

/// The drive a Pico shows up as while BOOTSEL is held.
fn drive() -> Option<String> {
    drive_named("RPI-RP2")
}

fn connect(port: &str) -> io::Result<File> {
    let file = OpenOptions::new().read(true).write(true).open(format!(r"\\.\{port}"))?;
    // Give up on a write after half a second, so a stuck Pico cannot hang us.
    // Reading only takes what is there already.
    let limits = COMMTIMEOUTS { WriteTotalTimeoutConstant: 500, ReadIntervalTimeout: u32::MAX, ..Default::default() };
    if unsafe { SetCommTimeouts(file.as_raw_handle(), &limits) } == 0 { return Err(io::Error::last_os_error()) }
    unsafe { PurgeComm(file.as_raw_handle(), PURGE_RXCLEAR) }; // old presses
    Ok(file)
}

/// Keeps the Pico up to date for as long as the app runs.
pub fn run(app: Arc<App>) {
    loop {
        if let Some((port, version)) = find() {
            let ended = follow(&app, &port, version);
            let mut p = app.pico.lock().unwrap();
            p.port = None;
            p.error = ended.err().filter(|_| find().is_some()).map(|e| e.to_string());
        }
        sleep(Duration::from_secs(1));
    }
}

fn follow(app: &App, port: &str, version: u16) -> io::Result<()> {
    let mut pico = connect(port)?;
    {
        let mut p = app.pico.lock().unwrap();
        (p.port, p.version, p.error) = (Some(port.into()), version, None);
    }
    let (mut seen, mut sent, mut line) = (0, None::<(u64, Instant)>, Vec::new());
    loop {
        for button in presses(&mut pico, &mut line)? { app.press(button) }
        seen = app.changed.wait(seen, Duration::from_millis(40));
        if sent.is_some_and(|(what, at)| what == seen && at.elapsed().as_millis() < 900) { continue }
        let (restart, wiping) = { let p = app.pico.lock().unwrap(); (p.installing.as_deref() == Some("waiting") && version >= 0x0200, p.wiping) };
        if restart && wiping { // an empty Pico cannot turn its display off anymore
            pico.write_all(b"look\t0\t0\t0\t1\t0\n")?;
            sleep(Duration::from_millis(300));
        }
        let message = if restart { "update\n".into() } else { lines(&app.state.lock().unwrap(), app.now(), version) };
        pico.write_all(message.as_bytes())?;
        if restart { return Ok(()) }
        sent = Some((seen, Instant::now()));
    }
}

/// The buttons that were pressed since the last look. `line` keeps an unfinished one.
fn presses(from: &mut impl Read, line: &mut Vec<u8>) -> io::Result<Vec<Button>> {
    let mut bytes = [0; 64];
    let n = from.read(&mut bytes)?;
    let mut out = Vec::new();
    for b in &bytes[..n] {
        if *b != b'\n' { if line.len() < 64 { line.push(*b) } continue }
        out.extend(std::str::from_utf8(line).ok().and_then(Button::named));
        line.clear();
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_empty_image_covers_everything() {
        let (all, real) = (blank(), &IMAGE[..512]);
        assert_eq!(all.len(), FLASH / 256 * 512);
        let word = |b: &[u8], i: usize| u32::from_le_bytes(b[i..i + 4].try_into().unwrap());
        for (n, b) in all.chunks(512).enumerate() {
            // Marked just like the real firmware.
            for i in [0, 4, 8, 16, 28, 508] { assert_eq!(word(b, i), word(real, i), "{i}") }
            assert_eq!([word(b, 12), word(b, 20), word(b, 24)], [0x1000_0000 + n as u32 * 256, n as u32, 8192]);
            assert!(b[32..288].iter().all(|b| *b == 0xff));
        }
    }

    #[test]
    fn hears_the_buttons() {
        let mut line = Vec::new();
        use Button::*;
        for (bytes, want) in [("but", &[][..]), ("ton\nbutton\nbu", &[View, View]), ("", &[]), ("zz\n", &[]), ("button\nnext\npause\nprevious\n", &[View, Next, Pause, Previous])] {
            assert_eq!(presses(&mut bytes.as_bytes(), &mut line).unwrap(), want, "{bytes:?}");
        }
    }
}

/// The memory of a Pico W.
const FLASH: usize = 2 << 20;

/// Nothing at all, for every part of its memory. The Pico finds nothing to start after
/// that, so it waits for new firmware. The part that does so is built in and stays.
fn blank() -> Vec<u8> {
    let count = (FLASH / 256) as u32;
    (0..count).flat_map(|n| {
        let mut block = [0u8; 512];
        for (i, word) in [0x0a32_4655, 0x9e5d_5157, 0x2000, 0x1000_0000 + n * 256, 256, n, count, 0xe48b_ff56].into_iter().enumerate() {
            block[i * 4..i * 4 + 4].copy_from_slice(&u32::to_le_bytes(word));
        }
        block[32..288].fill(0xff);
        block[508..].copy_from_slice(&0x0ab1_6f30u32.to_le_bytes());
        block
    }).collect()
}

/// Waits until the drive is there, or gone.
fn drive_is(there: bool, seconds: u64) -> bool {
    let start = Instant::now();
    while drive().is_some() != there {
        if start.elapsed().as_secs() >= seconds { return false }
        sleep(Duration::from_millis(100));
    }
    true
}

/// Puts the firmware on a Pico, or wipes everything on it. One that runs the firmware
/// already restarts by itself.
pub fn install(app: Arc<App>, wiping: bool) {
    let say = |what: &str| app.pico.lock().unwrap().installing = Some(what.into());
    {
        let mut p = app.pico.lock().unwrap();
        if matches!(p.installing.as_deref(), Some("goodbye" | "waiting" | "copying")) { return }
        p.wiping = wiping;
        if wiping && p.port.is_some() && drive().is_some() {
            p.installing = Some("Two boards are plugged in. Unplug the one you want to keep, then try again.".into());
            return;
        }
        p.installing = Some(if wiping && p.port.is_some() { "goodbye" } else { "waiting" }.into());
    }
    if app.pico.lock().unwrap().installing.as_deref() == Some("goodbye") {
        app.farewell();
        sleep(Duration::from_secs_f64(FAREWELL));
        let mut p = app.pico.lock().unwrap();
        // Whatever shows up next might be another one.
        p.installing = Some(if p.port.is_none() || drive().is_some() { "The Pico was unplugged, so nothing was wiped. Try again." } else { "waiting" }.into());
        if p.installing.as_deref() != Some("waiting") { return }
    }
    let start = Instant::now();
    let target = loop {
        if let Some(target) = drive() { break target }
        if start.elapsed().as_secs() > 60 { return say("No Pico showed up. Hold BOOTSEL while you plug it in, then try again.") }
        sleep(Duration::from_millis(500));
    };
    say("copying");
    if wiping {
        if let Err(error) = fs::write(Path::new(&target).join("wipe.uf2"), blank()) {
            sleep(Duration::from_secs(1));
            if drive().is_some() { return say(&format!("The wipe stopped halfway: {error}. Try again.")) }
        }
        // It restarts when all of it has arrived, and comes back empty.
        if !drive_is(false, 90) { return say("The Pico did not restart, so it may not be empty. Try again.") }
        return say(if drive_is(true, 30) { "done" } else { "The Pico did not come back, so it may not be empty. Unplug it, plug it in while you hold BOOTSEL, and try again." });
    }
    if let Err(error) = fs::write(Path::new(&target).join("grodd.uf2"), IMAGE) {
        sleep(Duration::from_secs(1));
        // If the drive is gone, it restarted with the new firmware before the copy was closed.
        if drive().is_some() { return say(&format!("Copying failed: {error}")) }
    }
    say("done");
}
