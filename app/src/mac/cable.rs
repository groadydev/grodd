//! What is plugged in, as macOS tells it.
use super::iokit::all;
pub use crate::unix::cable::{pico, ports, put, trouble, Cable};
use crate::unix::cable::Usb;
use std::path::Path;

pub fn usb() -> Vec<Usb> {
    all(c"IOSerialBSDClient").iter().filter_map(|t| {
        let port = t.text("IOCalloutDevice")?.strip_prefix("/dev/")?.to_string();
        let number = |key: &str| t.number(key).map(|n| n as u16);
        Some(Usb { port, vendor: number("idVendor")?, product: number("idProduct")?, serial: t.text("USB Serial Number").unwrap_or_default(), release: number("bcdDevice").unwrap_or(0) })
    }).collect()
}

/// The drive a Pico shows up as while BOOTSEL is held.
pub fn drive() -> Option<String> { Some("/Volumes/RPI-RP2".to_string()).filter(|d| Path::new(d).is_dir()) }

#[cfg(test)]
#[test]
fn asks_what_is_plugged_in() {
    for u in usb() { println!("{} {:04x}:{:04x} {} {:x}", u.port, u.vendor, u.product, u.serial, u.release) }
}
