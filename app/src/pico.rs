//! The Pico: finding it, telling it what to show, and updating its firmware.
use crate::engine::State;
use crate::windows::{drive_named, Key};
use crate::{App, Button};
use serde_json::{json, Value};
use std::{fs::{self, File, OpenOptions}, io::{self, Read, Write}, os::windows::io::AsRawHandle, path::Path, sync::Arc, thread::sleep, time::{Duration, Instant}};
use windows_sys::Win32::Devices::Communication::{PurgeComm, SetCommTimeouts, COMMTIMEOUTS, PURGE_RXCLEAR};

// The IDs, serial number and version set in firmware/pico/src/main.rs.
const DEVICE: &str = r"SYSTEM\CurrentControlSet\Enum\USB\VID_16C0&PID_27DD";
const SERIALS: [&str; 2] = ["GRODD", "DESKTOPCOMPANION"]; // the second one up to firmware 2.20
const FIRMWARE: u16 = 0x0234;
const IMAGE: &[u8] = include_bytes!("../../firmware/grodd.uf2");

/// What to send. firmware/scene/src/companion.rs reads it.
pub fn lines(s: &State, now: f64, version: u16) -> String {
    let (look, talk, i) = (&s.look, &s.talk, &s.info);
    let known = |n: Option<u8>| n.map_or("-".into(), |n| n.to_string());
    let (soon, period) = s.beat.map_or((0, 0), |(at, every)| (((at - now).rem_euclid(every) * 1000.0) as i64, (every * 1000.0).round() as i64));
    let scene = match &*s.scene { // what older firmware does not know yet
        "player" if version < 0x0232 && version >= 0x0220 => "music",
        "music" | "player" if version < 0x0220 => "happy",
        "controller" | "keyboard" if version < 0x0220 => "focused",
        scene => scene,
    };
    let mut song = if version >= 0x0234 { format!("theme\t{}\t{}\n", s.theme, s.air) } else { String::new() };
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
        talk.every, talk.who, talk.say, i.time, i.date, i.temp, i.sky, i.left, i.done, i.round, i.note,
        soon, period, if s.dress.is_empty() { String::new() } else { format!("\t1\t{}", if version < 0x0232 { s.dress.replace("throne", "kanye") } else { s.dress.clone() }) }, song, scene, known(s.wanted), s.dead as u8, known(s.profile), s.mission.as_deref().unwrap_or("").get(..96).unwrap_or(s.mission.as_deref().unwrap_or("")),
    );
    text.chars().map(|c| if c.is_ascii() { c } else { '?' }).collect()
}

#[derive(Default)]
pub struct Pico { port: Option<String>, version: u16, error: Option<String>, installing: Option<String> }

impl Pico {
    pub fn status(&self) -> Value {
        json!({
            "connected": self.port.is_some(), "port": self.port, "error": self.error, "drive": drive(),
            "version": format!("{}.{:02x}", self.version >> 8, self.version & 255),
            "outdated": self.port.is_some() && self.version < FIRMWARE, "installing": self.installing,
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
        let restart = app.pico.lock().unwrap().installing.as_deref() == Some("waiting") && version >= 0x0200;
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
    fn hears_the_buttons() {
        let mut line = Vec::new();
        use Button::*;
        for (bytes, want) in [("but", &[][..]), ("ton\nbutton\nbu", &[View, View]), ("", &[]), ("zz\n", &[]), ("button\nnext\npause\nprevious\n", &[View, Next, Pause, Previous])] {
            assert_eq!(presses(&mut bytes.as_bytes(), &mut line).unwrap(), want, "{bytes:?}");
        }
    }
}

/// Puts the firmware on a Pico. One that runs it already restarts by itself.
pub fn install(app: Arc<App>) {
    let say = |what: &str| app.pico.lock().unwrap().installing = Some(what.into());
    if matches!(app.pico.lock().unwrap().installing.as_deref(), Some("waiting" | "copying")) { return }
    say("waiting");
    let start = Instant::now();
    let target = loop {
        if let Some(target) = drive() { break target }
        if start.elapsed().as_secs() > 60 { return say("No Pico showed up. Hold BOOTSEL while you plug it in, then try again.") }
        sleep(Duration::from_millis(500));
    };
    say("copying");
    if let Err(error) = fs::write(Path::new(&target).join("grodd.uf2"), IMAGE) {
        sleep(Duration::from_secs(1));
        // If the drive is gone, it restarted with the new firmware before the copy was closed.
        if drive().is_some() { return say(&format!("Copying failed: {error}")) }
    }
    say("done");
}
