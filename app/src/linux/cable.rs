//! What is plugged in, from the files Linux has about it.
pub use crate::unix::cable::{pico, ports, put, trouble, Cable};
use crate::unix::{cable::Usb, output};
use std::{fs, path::Path, sync::Mutex, time::{Duration, Instant}};

pub fn usb() -> Vec<Usb> { usb_in(Path::new("/sys/class/tty")) }

fn usb_in(list: &Path) -> Vec<Usb> {
    fs::read_dir(list).into_iter().flatten().flatten().filter_map(|e| {
        let port = e.file_name().into_string().ok()?;
        if !port.starts_with("ttyACM") && !port.starts_with("ttyUSB") { return None }
        // The port is a part of the device, which is some folders up.
        let part = fs::canonicalize(e.path().join("device")).ok()?;
        let device = part.ancestors().take(5).find(|p| p.join("idVendor").is_file())?;
        let text = |name: &str| fs::read_to_string(device.join(name)).map(|t| t.trim().to_string()).unwrap_or_default();
        let number = |name: &str| u16::from_str_radix(&text(name), 16).unwrap_or(0);
        Some(Usb { port, vendor: number("idVendor"), product: number("idProduct"), serial: text("serial"), release: number("bcdDevice") })
    }).collect()
}

/// The drive a Pico shows up as while BOOTSEL is held. Not every desktop opens it by itself.
pub fn drive() -> Option<String> {
    static ASKED: Mutex<Option<Instant>> = Mutex::new(None);
    let disk = fs::canonicalize("/dev/disk/by-label/RPI-RP2").ok()?;
    let there = || place(&fs::read_to_string("/proc/mounts").ok()?, disk.to_str()?);
    if let Some(place) = there() { return Some(place) }
    {
        let mut asked = ASKED.lock().unwrap();
        if asked.is_some_and(|at| at.elapsed() < Duration::from_secs(3)) { return None }
        *asked = Some(Instant::now());
    }
    output("udisksctl", &["mount", "--no-user-interaction", "--block-device", disk.to_str()?]);
    there()
}

/// Where a disk is, in Linux's own list. Spaces and the like are numbers in there.
fn place(mounts: &str, disk: &str) -> Option<String> {
    let at = mounts.lines().find_map(|l| { let mut p = l.split(' '); (p.next()? == disk).then(|| p.next())? })?;
    Some([("\\040", " "), ("\\011", "\t"), ("\\134", "\\")].iter().fold(at.to_string(), |t, (a, b)| t.replace(a, b)))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finds_what_is_plugged_in() {
        let at = std::env::temp_dir().join(format!("grodd-usb-{}", std::process::id()));
        let _ = fs::remove_dir_all(&at);
        let device = at.join("devices/usb1/1-2");
        fs::create_dir_all(device.join("1-2:1.0")).unwrap();
        for (f, t) in [("idVendor", "2341\n"), ("idProduct", "0043\n"), ("serial", "9573\n"), ("bcdDevice", "0001\n")] { fs::write(device.join(f), t).unwrap() }
        for name in ["ttyACM0", "tty1"] {
            fs::create_dir_all(at.join("tty").join(name)).unwrap();
            std::os::unix::fs::symlink(device.join("1-2:1.0"), at.join("tty").join(name).join("device")).unwrap();
        }
        let all = usb_in(&at.join("tty"));
        assert_eq!(all.iter().map(|u| (&*u.port, u.vendor, u.product, &*u.serial, u.release)).collect::<Vec<_>>(), [("ttyACM0", 0x2341, 0x43, "9573", 1)]);
        fs::remove_dir_all(at).unwrap();
    }

    #[test]
    fn finds_the_drive() {
        let all = "/dev/sda1 / ext4 rw 0 0\n/dev/sdb1 /media/my\\040name/RPI-RP2 vfat rw 0 0\n";
        assert_eq!(place(all, "/dev/sdb1").as_deref(), Some("/media/my name/RPI-RP2"));
        assert_eq!(place(all, "/dev/sdb"), None);
    }
}
