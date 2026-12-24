//! The cables to an Arduino and a Pico, and the drive a Pico shows up as.
use super::{drive_named, Key};
use crate::{arduino::{Port, PATIENCE}, pico::SERIALS};
use std::{fs::{self, File, OpenOptions}, io::{self, Read, Write}, os::windows::io::AsRawHandle, path::Path, thread::sleep, time::Duration};
use windows_sys::Win32::Devices::Communication::{
    EscapeCommFunction, GetCommState, PurgeComm, SetCommState, SetCommTimeouts, CLRDTR, CLRRTS, COMMTIMEOUTS, DCB, PURGE_RXCLEAR, SETDTR, SETRTS,
};

pub struct Cable(File);

impl Cable {
    pub fn open(port: &str, baud: u32) -> io::Result<Cable> {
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

    /// The same for a Pico, which has no speed to set.
    pub fn pico(port: &str) -> io::Result<Cable> {
        let file = OpenOptions::new().read(true).write(true).open(format!(r"\\.\{port}"))?;
        // Give up on a write after half a second, so a stuck Pico cannot hang us.
        // Reading only takes what is there already.
        let limits = COMMTIMEOUTS { WriteTotalTimeoutConstant: 500, ReadIntervalTimeout: u32::MAX, ..Default::default() };
        if unsafe { SetCommTimeouts(file.as_raw_handle(), &limits) } == 0 { return Err(io::Error::last_os_error()) }
        unsafe { PurgeComm(file.as_raw_handle(), PURGE_RXCLEAR) }; // old presses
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
pub fn ports() -> Vec<(String, &'static str)> {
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

// The ID set in firmware/pico/src/main.rs.
const DEVICE: &str = r"SYSTEM\CurrentControlSet\Enum\USB\VID_16C0&PID_27DD";
/// The port and firmware version of a companion that is plugged in.
pub fn pico() -> Option<(String, u16)> {
    SERIALS.iter().find_map(|s| plugged_in(&format!(r"{DEVICE}\{s}")))
}
fn plugged_in(device: &str) -> Option<(String, u16)> {
    let ids = Key::machine(device)?.text("HardwareID")?;
    let port = Key::machine(&format!(r"{device}\Device Parameters"))?.text("PortName")?;
    let version = ids.lines().find_map(|l| u16::from_str_radix(l.split_once("REV_")?.1.get(..4)?, 16).ok()).unwrap_or(0);
    Key::machine(r"HARDWARE\DEVICEMAP\SERIALCOMM")?.texts().contains(&port).then_some((port, version))
}

/// The drive a Pico shows up as while BOOTSEL is held.
pub fn drive() -> Option<String> {
    drive_named("RPI-RP2")
}

/// Puts a file on that drive.
pub fn put(drive: &str, name: &str, file: &[u8]) -> io::Result<()> { fs::write(Path::new(drive).join(name), file) }

/// What went wrong with a port, in words.
pub fn trouble(error: io::Error, port: &str) -> String {
    match error.raw_os_error() {
        Some(5 | 32) => format!("Another program is using {port}. Close it, the Arduino IDE for example."),
        Some(2) => format!("Nothing is plugged in on {port}."),
        _ => error.to_string(),
    }
}
