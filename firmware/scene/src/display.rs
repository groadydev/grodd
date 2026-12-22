//! A 128x64 OLED with an SSD1306 chip, over I2C.
use crate::{Frame, Look};
use embedded_hal::i2c::I2c;

/// SSD1306 displays start at column 0. An SH1106 (most 1.3 inch ones) needs 2.
const FIRST_COLUMN: u8 = 0;

const SETUP: [u8; 21] = [
    0x00, // commands follow
    0xae, // off while setting up
    0xd5, 0x80, // clock
    0xa8, 63, // 64 rows
    0xd3, 0, // no vertical offset
    0x40, // start at row 0
    0x8d, 0x14, // make the panel's voltage from the 3.3 V supply
    0x20, 0x02, // address one page at a time
    0xda, 0x12, // how the 64 rows are wired
    0xd9, 0xf1, // charge time
    0xdb, 0x40, // voltage level
    0xa4, // show memory
    0x2e, // no scrolling
];

pub struct Display<I> {
    i2c: I,
    address: Option<u8>,
    shown: [Option<[u8; 128]>; 8],
    look: Option<Look>,
}

impl<I: I2c> Display<I> {
    pub fn new(i2c: I) -> Self {
        Display { i2c, address: None, shown: [None; 8], look: None }
    }

    /// Sends what changed. After a loose wire it starts over by itself.
    pub fn show(&mut self, frame: &Frame, look: Look) -> Result<(), I::Error> {
        let result = self.send(frame, look);
        if result.is_err() { (self.address, self.shown, self.look) = (None, [None; 8], None) }
        result
    }

    fn send(&mut self, frame: &Frame, look: Look) -> Result<(), I::Error> {
        let address = match self.address {
            Some(address) => address,
            None if self.i2c.write(0x3c, &SETUP).is_ok() => 0x3c,
            None => { self.i2c.write(0x3d, &SETUP)?; 0x3d }
        };
        let changed = self.look != Some(look);
        if changed {
            // Upright has the pins at the top. Turning needs every pixel sent again.
            let (columns, rows) = if look.flip { (0xa0, 0xc0) } else { (0xa1, 0xc8) };
            self.i2c.write(address, &[0x00, columns, rows, 0xa6 | look.invert as u8, 0x81, look.brightness])?;
            if self.look.map(|l| l.flip) != Some(look.flip) { self.shown = [None; 8] }
        }
        for i in 0..8 {
            let page = frame.page(i);
            if self.shown[i] == Some(page) { continue }
            let mut data = [0x40; 129]; // 0x40: pixels follow
            data[1..].copy_from_slice(&page);
            self.i2c.write(address, &[0x00, 0xb0 | i as u8, FIRST_COLUMN & 15, 0x10 | FIRST_COLUMN >> 4])?;
            self.i2c.write(address, &data)?;
            self.shown[i] = Some(page);
        }
        // Turned on only once the first picture is there, so no noise flashes.
        if changed { self.i2c.write(address, &[0x00, 0xaf & !(look.off as u8)])? }
        (self.address, self.look) = (Some(address), Some(look));
        Ok(())
    }
}
