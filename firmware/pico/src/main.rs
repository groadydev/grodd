//! Grodd, a desktop companion for the Raspberry Pi Pico W.
//!
//! Display: SDA on GP4 (pin 6), SCL on GP5 (pin 7), VCC on 3V3 (pin 36), GND on
//! pin 38. The PC talks to it over the USB cable, see app/src/pico.rs.
//!
//! The BOOTSEL button changes the screen. So does a push button between GP6 (pin 9)
//! and GND, if there is one. Three more can control the music: GP7 (pin 10) for the
//! previous song, GP8 (pin 11) for pause and GP9 (pin 12) for the next one. The PC is
//! told, and does the rest.
#![no_std]
#![no_main]

use core::cell::RefCell;
use critical_section::Mutex;
use panic_halt as _;
use rp2040_hal as hal;
use embedded_hal::digital::InputPin;
use hal::fugit::{ExtU32, RateExtU32};
use hal::pac::{self, interrupt};
use hal::usb::UsbBus;
use scene::display::Display;
use scene::Companion;
use usb_device::{bus::UsbBusAllocator, prelude::*};
use usbd_serial::SerialPort;

#[link_section = ".boot2"]
#[used]
pub static BOOT2: [u8; 256] = rp2040_boot2::BOOT_LOADER_GENERIC_03H;

const CRYSTAL: u32 = 12_000_000;
const FRAME: u64 = 33_000; // microseconds, about 30 pictures a second
const LINE: usize = 192;
const INBOX: usize = 4096; // a few messages, each with a cover
/// Shown in the helper app. Raise it together with FIRMWARE in app/src/pico.rs.
const VERSION: u16 = 0x0234;

struct Usb {
    device: UsbDevice<'static, UsbBus>,
    serial: SerialPort<'static, UsbBus>,
    /// The line being received, and the whole ones waiting to be read.
    line: [u8; LINE],
    len: usize,
    inbox: [u8; INBOX],
    used: usize,
}
static USB: Mutex<RefCell<Option<Usb>>> = Mutex::new(RefCell::new(None));

/// USB is served right when the PC asks, however busy the drawing is.
#[interrupt]
fn USBCTRL_IRQ() {
    critical_section::with(|cs| {
        let mut usb = USB.borrow_ref_mut(cs);
        let Some(usb) = usb.as_mut() else { return };
        if !usb.device.poll(&mut [&mut usb.serial]) { return }
        let mut bytes = [0; 64];
        while let Ok(n @ 1..) = usb.serial.read(&mut bytes) {
            for &b in &bytes[..n] {
                if b == b'\n' {
                    // len goes past LINE when a line is too long to be ours
                    let end = usb.used + usb.len;
                    if usb.len <= LINE && end < INBOX {
                        usb.inbox[usb.used..end].copy_from_slice(&usb.line[..usb.len]);
                        usb.inbox[end] = b'\n';
                        usb.used = end + 1;
                    }
                    usb.len = 0;
                } else {
                    if usb.len < LINE { usb.line[usb.len] = b }
                    usb.len = (usb.len + 1).min(LINE + 1);
                }
            }
        }
    });
}

/// Is BOOTSEL held down? It shares a wire with the flash chip the program is read
/// from, so that has to rest for a moment (about 30 microseconds). Until it is back,
/// everything must happen in RAM, without interrupts.
fn bootsel() -> bool {
    /// Lets go of the wire, waits until it settles, reads it and takes it back.
    #[inline(never)]
    #[link_section = ".data.bootsel"]
    unsafe extern "C" fn read(pin: *mut u32, let_go: u32) -> u32 {
        let status;
        core::arch::asm!(
            "ldr {before}, [{pin}, #4]",
            "str {value}, [{pin}, #4]",
            "2:",
            "subs {value}, #8",
            "bne 2b",
            "ldr {value}, [{pin}, #0]",
            "str {before}, [{pin}, #4]",
            "dsb",
            before = out(reg) _,
            pin = in(reg) pin,
            value = inlateout(reg) let_go => status,
        );
        status
    }
    const FLASH_SELECT: *mut u32 = 0x4001_8008 as _; // IO_QSPI: GPIO_QSPI_SS_STATUS, then its CTRL
    const OUTPUT_OFF: u32 = 2 << 12; // CTRL.OEOVER; also how long to wait
    const HIGH: u32 = 1 << 17; // STATUS.INFROMPAD
    // Through a pointer, since RAM is too far from flash for a plain call.
    let read = core::hint::black_box(read as unsafe extern "C" fn(*mut u32, u32) -> u32);
    critical_section::with(|_| unsafe { read(FLASH_SELECT, OUTPUT_OFF) } & HIGH == 0)
}

#[hal::entry]
fn main() -> ! {
    let mut pac = pac::Peripherals::take().unwrap();
    let mut watchdog = hal::Watchdog::new(pac.WATCHDOG);
    let clocks = hal::clocks::init_clocks_and_plls(
        CRYSTAL, pac.XOSC, pac.CLOCKS, pac.PLL_SYS, pac.PLL_USB, &mut pac.RESETS, &mut watchdog,
    )
    .ok()
    .unwrap();
    let timer = hal::Timer::new(pac.TIMER, &mut pac.RESETS, &clocks);
    let sio = hal::Sio::new(pac.SIO);
    let pins = hal::gpio::Pins::new(pac.IO_BANK0, pac.PADS_BANK0, sio.gpio_bank0, &mut pac.RESETS);

    let bus = UsbBus::new(pac.USBCTRL_REGS, pac.USBCTRL_DPRAM, clocks.usb_clock, true, &mut pac.RESETS);
    let bus: &'static UsbBusAllocator<UsbBus> =
        cortex_m::singleton!(: UsbBusAllocator<UsbBus> = UsbBusAllocator::new(bus)).unwrap();
    let serial = SerialPort::new(bus);
    // A shared ID for serial devices; the serial number is what tells it apart.
    let device = UsbDeviceBuilder::new(bus, UsbVidPid(0x16c0, 0x27dd))
        .strings(&[StringDescriptors::default()
            .manufacturer("github.com/groadydev")
            .product("Grodd")
            .serial_number("GRODD")])
        .unwrap()
        .device_release(VERSION)
        .device_class(usbd_serial::USB_CLASS_CDC)
        .build();
    critical_section::with(|cs| {
        USB.borrow_ref_mut(cs).replace(Usb { device, serial, line: [0; LINE], len: 0, inbox: [0; INBOX], used: 0 })
    });
    unsafe { pac::NVIC::unmask(pac::Interrupt::USBCTRL_IRQ) };

    let i2c = hal::I2C::i2c0(
        pac.I2C0, pins.gpio4.reconfigure(), pins.gpio5.reconfigure(), 400.kHz(), &mut pac.RESETS, &clocks.system_clock,
    );
    let mut display = Display::new(i2c);

    let mut buttons = [
        (pins.gpio6.into_pull_up_input().into_dyn_pin(), &b"button\n"[..]),
        (pins.gpio7.into_pull_up_input().into_dyn_pin(), b"previous\n"),
        (pins.gpio8.into_pull_up_input().into_dyn_pin(), b"pause\n"),
        (pins.gpio9.into_pull_up_input().into_dyn_pin(), b"next\n"),
    ];
    let mut held = [true; 4]; // a button held since the start is not a press

    let micros = || timer.get_counter().ticks();
    let mut companion = Companion::new((micros() / 1000) as i64);
    let mut next = micros();
    watchdog.start(2.secs()); // starts over if anything ever hangs
    loop {
        watchdog.feed();
        let now = (micros() / 1000) as i64;
        let mut inbox = [0; INBOX];
        let used = critical_section::with(|cs| {
            let mut usb = USB.borrow_ref_mut(cs);
            let Some(usb) = usb.as_mut() else { return 0 };
            inbox[..usb.used].copy_from_slice(&usb.inbox[..usb.used]);
            core::mem::take(&mut usb.used)
        });
        for line in inbox[..used].split(|&b| b == b'\n') {
            if line == b"update" { // same as holding BOOTSEL: shows up as a drive
                watchdog.disable();
                hal::rom_data::reset_to_usb_boot(0, 0);
            }
            companion.hear(line, now);
        }
        // Looked at once per picture, which also skips a button's bouncing.
        for (i, (pin, name)) in buttons.iter_mut().enumerate() {
            let down = pin.is_low().unwrap_or(false) || i == 0 && bootsel();
            if down && !held[i] && companion.connected(now) {
                critical_section::with(|cs| {
                    if let Some(usb) = USB.borrow_ref_mut(cs).as_mut() { let _ = usb.serial.write(name); }
                });
            }
            held[i] = down;
        }
        // Without a display it simply keeps looking for one.
        let _ = display.show(&companion.show(now, micros() as u32), companion.look(now));
        next = (next + FRAME).max(micros()); // a slow picture never causes a rush
        while micros() < next { cortex_m::asm::nop() }
    }
}
