//! The cables to an Arduino and a Pico, and the drive a Pico shows up as.
use crate::{arduino::{Port, PATIENCE}, os::cable::usb, pico::SERIALS};
use libc::{c_int, tcflush, tcgetattr, tcsetattr, termios};
use std::{fs::{File, OpenOptions}, io::{self, ErrorKind, Read, Write}, os::{fd::AsRawFd, unix::fs::OpenOptionsExt}, path::Path, thread::sleep, time::Duration};

/// Something on USB with a port, by its name in /dev.
pub struct Usb { pub port: String, pub vendor: u16, pub product: u16, pub serial: String, pub release: u16 }

pub struct Cable { file: File, patience: u32 }

impl Cable {
    pub fn open(port: &str, baud: u32) -> io::Result<Cable> { Self::with(port, baud, PATIENCE) }
    /// The same for a Pico, which has no speed. Reading only takes what is there already.
    pub fn pico(port: &str) -> io::Result<Cable> { Self::with(port, 115_200, 0) }

    fn with(port: &str, baud: u32, patience: u32) -> io::Result<Cable> {
        if port.contains('/') { return Err(ErrorKind::NotFound.into()) }
        let file = OpenOptions::new().read(true).write(true).custom_flags(libc::O_NOCTTY | libc::O_NONBLOCK).open(Path::new("/dev").join(port))?;
        let (f, good) = (file.as_raw_fd(), |done: c_int| if done == 0 { Ok(()) } else { Err(io::Error::last_os_error()) });
        unsafe {
            good(libc::ioctl(f, libc::TIOCEXCL as _))?; // nobody else for now
            let mut set: termios = std::mem::zeroed();
            good(tcgetattr(f, &mut set))?;
            libc::cfmakeraw(&mut set);
            set.c_cflag |= libc::CLOCAL | libc::CREAD;
            // Closing it does not restart the Arduino.
            set.c_cflag &= !(libc::HUPCL | libc::CRTSCTS | libc::CSTOPB | libc::PARENB);
            (set.c_cc[libc::VMIN], set.c_cc[libc::VTIME]) = (0, 0);
            speed(f, &mut set, baud)?;
            tcflush(f, libc::TCIFLUSH);
        }
        Ok(Cable { file, patience })
    }

    /// Waits until there is something to read, or room to write. False when that takes too long.
    fn wait(&self, what: i16, most: u32) -> io::Result<bool> {
        let mut p = libc::pollfd { fd: self.file.as_raw_fd(), events: what, revents: 0 };
        let n = unsafe { libc::poll(&mut p, 1, most as c_int) };
        if n < 0 { let e = io::Error::last_os_error(); return if e.kind() == ErrorKind::Interrupted { Ok(false) } else { Err(e) } }
        if p.revents & what == 0 && p.revents != 0 { return Err(io::Error::new(ErrorKind::BrokenPipe, "It was unplugged")) }
        Ok(n > 0)
    }
}

#[cfg(target_os = "linux")]
unsafe fn speed(f: c_int, set: &mut termios, baud: u32) -> io::Result<()> {
    let code = match baud { 57_600 => libc::B57600, 115_200 => libc::B115200, 500_000 => libc::B500000, _ => return Err(ErrorKind::InvalidInput.into()) };
    if libc::cfsetspeed(set, code) != 0 || tcsetattr(f, libc::TCSANOW, set) != 0 { return Err(io::Error::last_os_error()) }
    Ok(())
}
/// The usual way only knows some speeds, so then there is a second step for the real one.
#[cfg(target_os = "macos")]
unsafe fn speed(f: c_int, set: &mut termios, baud: u32) -> io::Result<()> {
    const IOSSIOSPEED: libc::c_ulong = 0x8008_5402;
    if libc::cfsetspeed(set, libc::B9600) != 0 || tcsetattr(f, libc::TCSANOW, set) != 0 { return Err(io::Error::last_os_error()) }
    let baud = baud as libc::speed_t;
    // What is no real port, as in a test, does not know this.
    if libc::ioctl(f, IOSSIOSPEED, &baud) != 0 && io::Error::last_os_error().raw_os_error() != Some(libc::ENOTTY) { return Err(io::Error::last_os_error()) }
    Ok(())
}

impl Read for Cable {
    fn read(&mut self, to: &mut [u8]) -> io::Result<usize> {
        if !self.wait(libc::POLLIN, self.patience)? { return Ok(0) }
        match self.file.read(to) { Err(e) if e.kind() == ErrorKind::WouldBlock => Ok(0), n => n }
    }
}
impl Write for Cable {
    fn write(&mut self, from: &[u8]) -> io::Result<usize> {
        // Gives up after half a second, so one that is stuck cannot hang us.
        if !self.wait(libc::POLLOUT, 500)? { return Err(io::Error::new(ErrorKind::TimedOut, "It stopped listening")) }
        self.file.write(from)
    }
    fn flush(&mut self) -> io::Result<()> { Ok(()) }
}
impl Port for Cable {
    fn restart(&mut self) {
        let lines: c_int = libc::TIOCM_DTR | libc::TIOCM_RTS;
        unsafe { libc::ioctl(self.file.as_raw_fd(), libc::TIOCMBIC as _, &lines); }
        sleep(Duration::from_millis(250));
        unsafe { libc::ioctl(self.file.as_raw_fd(), libc::TIOCMBIS as _, &lines); }
        sleep(Duration::from_millis(100));
    }
}

/// Ports that could be an Arduino, with the name of the chip that makes them. A Nano,
/// or a copy of an Uno, has a chip that other things use too, so you pick the port.
pub fn ports() -> Vec<(String, &'static str)> {
    let mut out: Vec<_> = usb().into_iter().filter_map(|u| {
        let name = match u.vendor { 0x2341 | 0x2a03 => "Arduino", 0x1a86 => "CH340", 0x0403 => "FTDI", 0x10c4 => "CP210x", _ => return None };
        Some((u.port, name))
    }).collect();
    out.sort();
    out.dedup();
    out
}

/// The port and firmware version of a companion that is plugged in. The ID is set in
/// firmware/pico/src/main.rs.
pub fn pico() -> Option<(String, u16)> {
    usb().into_iter().find(|u| (u.vendor, u.product) == (0x16c0, 0x27dd) && SERIALS.contains(&&*u.serial)).map(|u| (u.port, u.release))
}

/// Puts a file on a drive, and waits until all of it is there.
pub fn put(drive: &str, name: &str, file: &[u8]) -> io::Result<()> {
    let mut to = File::create(Path::new(drive).join(name))?;
    to.write_all(file)?;
    // Not every kind of drive knows the thorough way.
    if to.sync_all().is_err() && unsafe { libc::fsync(to.as_raw_fd()) } != 0 { return Err(io::Error::last_os_error()) }
    Ok(())
}

/// What went wrong with a port, in words.
pub fn trouble(error: io::Error, port: &str) -> String {
    match error.raw_os_error() {
        Some(libc::EBUSY) => format!("Another program is using {port}. Close it, the Arduino IDE for example."),
        Some(libc::ENOENT | libc::ENODEV | libc::ENXIO) => format!("Nothing is plugged in on {port}."),
        Some(libc::EACCES | libc::EPERM) if cfg!(target_os = "linux") => format!("Your account may not use {port}. Run this in a terminal, then restart the computer: sudo usermod -aG dialout $USER"),
        _ => error.to_string(),
    }
}

#[cfg(test)]
#[test]
fn talks_over_a_port() {
    use std::os::fd::FromRawFd;
    // Two ends of a port that only exists here.
    let (mut far, mut near) = (0, 0);
    assert_eq!(unsafe { libc::openpty(&mut far, &mut near, std::ptr::null_mut(), std::ptr::null_mut(), std::ptr::null_mut()) }, 0);
    let mut far = unsafe { File::from_raw_fd(far) };
    let name = unsafe { std::ffi::CStr::from_ptr(libc::ttyname(near)) }.to_str().unwrap().to_string();
    let _near = unsafe { File::from_raw_fd(near) };
    let port = Path::new("/dev").join(&name);
    let mut set: termios = unsafe { std::mem::zeroed() };
    let file = OpenOptions::new().read(true).write(true).custom_flags(libc::O_NOCTTY | libc::O_NONBLOCK).open(port).unwrap();
    unsafe { tcgetattr(file.as_raw_fd(), &mut set); libc::cfmakeraw(&mut set); speed(file.as_raw_fd(), &mut set, 500_000).unwrap(); }
    let mut cable = Cable { file, patience: PATIENCE };
    let mut to = [0; 8];
    assert_eq!(cable.read(&mut to).unwrap(), 0, "nothing yet");
    cable.write_all(&[0xa5, 0, b'\n', 0xff]).unwrap();
    far.read_exact(&mut to[..4]).unwrap();
    assert_eq!(to[..4], [0xa5, 0, b'\n', 0xff], "every byte as it is");
    far.write_all(b"ok\r\n").unwrap();
    assert_eq!((cable.read(&mut to).unwrap(), &to[..4]), (4, &b"ok\r\n"[..]));
    assert!(Cable::open("no-such-port", 115_200).is_err_and(|e| trouble(e, "x").starts_with("Nothing is plugged in")));
}
