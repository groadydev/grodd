//! A 128x64 picture with one bit per pixel, and the shapes drawn on it.
use crate::art::{Art, FONT};
use crate::themes::{Air, Theme};

/// The degree sign, in Latin-1.
pub const DEGREE: u8 = 0xb0;

pub const W: i32 = 128;
pub const H: i32 = 64;

/// Rounds halves up, like JavaScript's Math.round.
pub fn round(v: f64) -> i32 {
    libm::floor(v + 0.5) as i32
}

#[derive(Clone)]
pub struct Frame {
    /// One number per row. Bit x is the pixel in column x.
    pub rows: [u128; H as usize],
    /// What everyone on it wears.
    pub theme: Option<&'static Theme>,
    /// What the weather on it is.
    pub air: Option<&'static Air>,
}

impl Default for Frame {
    fn default() -> Self {
        Frame { rows: [0; H as usize], theme: None, air: None }
    }
}

impl Frame {
    pub fn set(&mut self, x: i32, y: i32, on: bool) {
        if (0..W).contains(&x) && (0..H).contains(&y) {
            let bit = 1u128 << x;
            if on { self.rows[y as usize] |= bit } else { self.rows[y as usize] &= !bit }
        }
    }

    pub fn rect(&mut self, x: i32, y: i32, w: i32, h: i32, on: bool) {
        let (x0, x1) = (x.max(0), (x + w).min(W));
        if x0 >= x1 { return }
        let mask = (u128::MAX >> (W - (x1 - x0))) << x0;
        for row in y.max(0)..(y + h).min(H) {
            if on { self.rows[row as usize] |= mask } else { self.rows[row as usize] &= !mask }
        }
    }

    pub fn disc(&mut self, cx: f64, cy: f64, r: f64, on: bool) {
        for y in libm::ceil(cy - r) as i32..=libm::floor(cy + r) as i32 {
            for x in libm::ceil(cx - r) as i32..=libm::floor(cx + r) as i32 {
                let (dx, dy) = ((x as f64 - cx) / r, (y as f64 - cy) / r);
                if dx * dx + dy * dy <= 1.0 { self.set(x, y, on) }
            }
        }
    }

    pub fn round(&mut self, x: i32, y: i32, w: i32, h: i32, r: i32, on: bool) {
        for j in 0..h {
            for i in 0..w {
                if in_round(i, j, w, h, r) { self.set(x + i, y + j, on) }
            }
        }
    }

    pub fn art(&mut self, art: Art, x: i32, y: i32) {
        for (row, j) in art.iter().zip(0..) {
            for (c, i) in row.bytes().zip(0..) {
                if c == b'#' { self.set(x + i, y + j, true) }
            }
        }
    }

    /// Adds a stored picture whose first row lands on row y.
    /// Every pixel of the art as a square of k.
    pub fn big_art(&mut self, art: Art, x: i32, y: i32, k: i32) {
        for (row, j) in art.iter().zip(0..) {
            for (c, i) in row.bytes().zip(0..) { if c == b'#' { self.rect(x + i * k, y + j * k, k, k, true) } }
        }
    }
    pub fn picture(&mut self, rows: &[u128], y: i32) {
        for (row, j) in rows.iter().zip(y..) {
            if (0..H).contains(&j) { self.rows[j as usize] |= row }
        }
    }

    pub fn text(&mut self, text: &[u8], mut x: i32, y: i32, scale: i32) {
        for &c in text {
            for (&bits, i) in glyph(c).iter().zip(0..) {
                for j in 0..8 {
                    if bits >> j & 1 == 1 { self.rect(x + i * scale, y + j * scale, scale, scale, true) }
                }
            }
            x += (glyph(c).len() as i32 + 1) * scale;
        }
    }

    /// Moves everything below the top strip up, to free the bottom line.
    pub fn lift(&mut self, n: usize) {
        self.rows.copy_within(16 + n.., 16);
        self.rows[H as usize - n..].fill(0);
    }

    /// The bytes an SSD1306 expects for one page: 8 rows, lowest bit on top.
    pub fn page(&self, page: usize) -> [u8; W as usize] {
        let mut out = [0; W as usize];
        for (j, row) in self.rows[page * 8..page * 8 + 8].iter().enumerate() {
            for (byte, i) in row.to_le_bytes().iter().zip(0..) {
                if *byte == 0 { continue }
                for b in 0..8 { out[i * 8 + b] |= (byte >> b & 1) << j }
            }
        }
        out
    }
}

/// Is cell (i, j) inside a w by h box with corner radius r?
pub fn in_round(i: i32, j: i32, w: i32, h: i32, r: i32) -> bool {
    let r = (2 * r).min(w).min(h); // everything is doubled, so halves stay whole
    let (x, y) = (2 * i + 1, 2 * j + 1);
    let dx = (r - x).max(x - (2 * w - r)).max(0);
    let dy = (r - y).max(y - (2 * h - r)).max(0);
    dx * dx + dy * dy <= r * r
}

pub fn glyph(c: u8) -> &'static [u8] {
    if c == DEGREE { return &[2, 5, 2] }
    let i = (c as usize).wrapping_sub(32);
    FONT.get(i).unwrap_or(&FONT[31])
}

pub fn text_width(text: &[u8]) -> i32 {
    text.iter().map(|&c| glyph(c).len() as i32 + 1).sum::<i32>() - 1
}
