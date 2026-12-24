//! A simulated Arduino Uno with a display, for the tests. It runs the real program,
//! one instruction of its ATmega328P at a time, with the parts of the chip that the
//! program and Arduino's bootloaders use.
use crate::arduino::{Port, PATIENCE};
use std::{collections::VecDeque, io::{self, Read, Write}};

const HZ: u64 = 16_000_000;
const SREG: usize = 0x5f;
const PIND: usize = 0x29;
const TIFR0: usize = 0x35;
const TIFR1: usize = 0x36;
const MCUSR: usize = 0x54;
const EECR: usize = 0x3f;
const SPMCSR: usize = 0x57;
const WDTCSR: usize = 0x60;
const C: u8 = 0;
const Z: u8 = 1;
const N: u8 = 2;
const V: u8 = 3;
const S: u8 = 4;
const H: u8 = 5;
const T: u8 = 6;
const I: u8 = 7;
const TWBR: usize = 0xb8;
const TWSR: usize = 0xb9;
const TWDR: usize = 0xbb;
const TWCR: usize = 0xbc;
const UCSR0A: usize = 0xc0;
const UCSR0B: usize = 0xc1;
const UBRR: usize = 0xc4;
const UDR: usize = 0xc6;

/// The display's side of the wires.
pub struct Screen { pub pixels: [[u8; 128]; 8], pub on: bool, pub inverse: bool, pub turned: bool, pub contrast: u8, page: usize, column: usize, control: Option<u8>, command: Option<u8> }
impl Screen {
    fn new() -> Screen { Screen { pixels: [[0; 128]; 8], on: false, inverse: false, turned: false, contrast: 0, page: 0, column: 0, control: None, command: None } }
    fn hear(&mut self, b: u8) {
        match (self.control, self.command.take()) {
            (None, _) => self.control = Some(b),
            (Some(0x40), _) => { self.pixels[self.page][self.column] = b; self.column = (self.column + 1) % 128 }
            (_, Some(0x81)) => self.contrast = b,
            (_, Some(_)) => {}
            _ => match b {
                0x00..=0x0f => self.column = self.column & 0x70 | b as usize,
                0x10..=0x17 => self.column = self.column & 15 | (b as usize & 7) << 4,
                0xb0..=0xb7 => self.page = b as usize & 7,
                0xae | 0xaf => self.on = b & 1 == 1,
                0xa6 | 0xa7 => self.inverse = b & 1 == 1,
                0xa0 | 0xa1 => self.turned = b == 0xa0,
                0x81 | 0x20 | 0x8d | 0xa8 | 0xd3 | 0xd5 | 0xd9 | 0xda | 0xdb => self.command = Some(b),
                0xc0 | 0xc8 | 0x40 | 0xa4 | 0x2e => {}
                _ => panic!("the display does not know {b:#x}"),
            },
        }
    }
}

pub struct Uno {
    pub flash: Vec<u8>,
    /// What programs saved.
    pub eeprom: Vec<u8>,
    pub screen: Screen,
    /// The speed on the PC's side.
    pub baud: u32,
    /// The buttons that are held, the one on D2 first.
    pub buttons: u8,
    /// How much faster its clock runs than it does.
    pub haste: u64,
    /// Bytes that came too fast for it.
    pub lost: usize,
    boot: usize,
    m: Vec<u8>,
    pc: usize,
    now: u64,
    coming: VecDeque<(u64, u8)>,
    waiting: VecDeque<u8>,
    going: VecDeque<(u64, u8)>,
    sent: u64,
    tick: u64,
    slow: (u64, u64),
    dog: u64,
    wire: Option<(u64, u8)>,
    first: bool,
    loose: bool,
    page: [u8; 128],
    /// Until when it saves, and when it was told that it may.
    saving: (u64, u64),
}

impl Uno {
    pub fn with(program: &[u8], baud: u32) -> Uno {
        let mut flash = vec![0xff; 0x8000];
        flash[..program.len()].copy_from_slice(program);
        let mut u = Uno {
            flash, eeprom: vec![0xff; 1024], saving: (0, 0), screen: Screen::new(), baud, buttons: 0, haste: 1, lost: 0, boot: 0, m: vec![0; 0x900], pc: 0, now: 0,
            coming: Default::default(), waiting: Default::default(), going: Default::default(), sent: 0, tick: 0, slow: (0, u64::MAX), dog: 0,
            wire: None, first: false, loose: false, page: [0xff; 128],
        };
        u.reset(2);
        u
    }
    pub fn with_bootloader(hex: &str, start: usize, baud: u32) -> Uno {
        let mut u = Uno::with(&[], baud);
        for line in hex.lines().filter(|l| l.get(7..9) == Some("00")) {
            let b = (1..line.trim().len()).step_by(2).map(|i| u8::from_str_radix(&line[i..i + 2], 16).unwrap()).collect::<Vec<_>>();
            let at = (b[1] as usize) << 8 | b[2] as usize;
            u.flash[at..at + b[0] as usize].copy_from_slice(&b[4..4 + b[0] as usize]);
        }
        u.boot = start / 2;
        u.reset(2);
        u
    }
    pub fn seconds(&self) -> f64 { self.now as f64 / HZ as f64 }
    pub fn unplug(&mut self, loose: bool) { self.loose = loose }
    /// Lets it run for this long, by its own clock.
    pub fn wait(&mut self, seconds: f64) {
        let end = self.now + (seconds * HZ as f64) as u64 / self.haste;
        while self.now < end { self.step() }
    }
    fn reset(&mut self, why: u8) {
        self.m[..0x100].fill(0);
        self.m[MCUSR] = why;
        self.m[TWSR] = 0xf8;
        self.pc = self.boot;
        self.dog = self.now;
        (self.wire, self.slow) = (None, (0, u64::MAX));
        self.waiting.clear();
        self.m[0x5d] = 0xff;
        self.m[0x5e] = 0x08;
    }

    // ------------------------------------------------------- memory and parts
    /// Cycles for a byte at the speed it chose, and whether the PC understands that.
    fn speed(&self) -> (u64, bool) {
        let div = (self.m[UBRR] as u64 | (self.m[UBRR + 1] as u64) << 8) + 1;
        let bit = div * if self.m[UCSR0A] & 2 != 0 { 8 } else { 16 };
        let real = HZ as f64 / bit as f64;
        (bit * 10, (real / self.baud as f64 - 1.0).abs() < 0.03)
    }
    fn get(&mut self, a: usize) -> u8 {
        match a {
            PIND => !(self.buttons << 2),
            0x46 => ((self.now - self.tick) * self.haste / 64) as u8, // TCNT0
            EECR => ((self.now < self.saving.0) as u8) << 1,
            TIFR1 => (self.now >= self.slow.1) as u8,
            UCSR0A => self.m[a] & 2 | (!self.waiting.is_empty() as u8) << 7 | ((self.now >= self.sent) as u8 * 0x60),
            UDR => self.waiting.pop_front().unwrap_or(0),
            TWCR => self.m[a] & 0x7f | (self.wire.is_some_and(|w| self.now >= w.0) as u8) << 7,
            TWSR => self.wire.map_or(0xf8, |w| w.1),
            _ => self.m[a],
        }
    }
    fn set(&mut self, a: usize, v: u8) {
        match a {
            PIND => {}
            EECR => {
                if v & 2 != 0 && self.now >= self.saving.0 && self.now - self.saving.1 <= 4 {
                    let to = u16::from_le_bytes([self.m[0x41], self.m[0x42]]) as usize & 1023;
                    self.eeprom[to] = self.m[0x40];
                    self.saving.0 = self.now + HZ * 34 / 10_000;
                }
                if v & 4 != 0 { self.saving.1 = self.now }
                if v & 1 != 0 { self.m[0x40] = self.eeprom[u16::from_le_bytes([self.m[0x41], self.m[0x42]]) as usize & 1023] }
            }
            TIFR0 => self.m[a] &= !v,
            TIFR1 => if v & 1 != 0 && self.now >= self.slow.1 { self.slow.1 = u64::MAX },
            0x84 => { self.m[a] = v; let from = (self.m[0x85] as u64) << 8 | v as u64; self.slow = (self.now, self.now + (65536 - from) * 1024) }
            WDTCSR => { self.m[a] = v; self.dog = self.now }
            UDR => {
                let (byte, right) = self.speed();
                self.sent = self.now + byte;
                self.going.push_back((self.sent, if right { v } else { v ^ 0x5a }));
            }
            TWCR => {
                self.m[a] = v & 0x6f;
                if v & 0x04 == 0 { self.wire = None; return }
                if v & 0x80 == 0 { return }
                let bit = 16 + 2 * self.m[TWBR] as u64;
                if v & 0x20 != 0 { // start
                    (self.first, self.screen.control, self.screen.command) = (true, None, None);
                    self.wire = Some((self.now + 2 * bit, 0x08));
                } else if v & 0x10 != 0 { // stop
                    self.m[a] &= !0x10;
                    self.wire = None;
                } else {
                    let b = self.m[TWDR];
                    let status = match (self.first, self.loose) {
                        (true, false) if b == 0x3c << 1 => 0x18,
                        (true, _) => 0x20,
                        (false, true) => 0x30,
                        _ => { self.screen.hear(b); 0x28 }
                    };
                    self.first = false;
                    self.wire = Some((self.now + 9 * bit, status));
                }
            }
            _ => self.m[a] = v,
        }
    }
    fn parts(&mut self) {
        if (self.now - self.tick) * self.haste >= 64 * 256 && self.m[0x45] & 7 != 0 {
            self.tick += 64 * 256 / self.haste;
            self.m[TIFR0] |= 1;
        }
        while self.coming.front().is_some_and(|c| c.0 <= self.now) {
            let b = self.coming.pop_front().unwrap().1;
            if self.m[UCSR0B] & 0x10 == 0 { continue }
            if self.waiting.len() == 2 { self.lost += 1; continue }
            let right = self.speed().1;
            self.waiting.push_back(if right { b } else { b ^ 0x5a });
        }
        if self.m[WDTCSR] & 8 != 0 {
            let w = self.m[WDTCSR];
            if self.now - self.dog > (HZ / 64) << (w & 7 | w >> 2 & 8) { return self.reset(8) }
        }
        if self.m[SREG] >> I & 1 == 1 {
            if self.m[TIFR0] & self.m[0x6e] & 1 != 0 { self.m[TIFR0] &= !1; self.interrupt(0x20) }
            else if !self.waiting.is_empty() && self.m[UCSR0B] & 0x80 != 0 { self.interrupt(0x24) }
        }
    }
    fn interrupt(&mut self, to: usize) {
        self.push_pc(self.pc);
        self.m[SREG] &= 0x7f;
        self.pc = to;
        self.now += 5;
    }

    // -------------------------------------------------------- the processor
    fn word(&self, at: usize) -> u16 { u16::from_le_bytes([self.flash[at * 2 & 0x7fff], self.flash[(at * 2 + 1) & 0x7fff]]) }
    fn pair(&self, r: usize) -> u16 { u16::from_le_bytes([self.m[r], self.m[r + 1]]) }
    fn set_pair(&mut self, r: usize, v: u16) { self.m[r..r + 2].copy_from_slice(&v.to_le_bytes()) }
    fn push(&mut self, v: u8) { let sp = self.pair(0x5d); self.m[sp as usize] = v; self.set_pair(0x5d, sp - 1) }
    fn pop(&mut self) -> u8 { let sp = self.pair(0x5d) + 1; self.set_pair(0x5d, sp); self.m[sp as usize] }
    fn push_pc(&mut self, pc: usize) { self.push(pc as u8); self.push((pc >> 8) as u8) }
    fn pop_pc(&mut self) -> usize { let high = self.pop() as usize; high << 8 | self.pop() as usize }
    fn flag(&self, f: u8) -> bool { self.m[SREG] >> f & 1 == 1 }
    fn flags(&mut self, list: &[(u8, bool)]) { for &(f, on) in list { self.m[SREG] = self.m[SREG] & !(1 << f) | (on as u8) << f } }
    /// N, Z and S after a result; V must be known.
    fn result(&mut self, r: u8, v: bool) { let n = r > 127; self.flags(&[(N, n), (Z, r == 0), (V, v), (S, n != v)]) }
    fn add(&mut self, a: u8, b: u8, c: bool) -> u8 {
        let r = a.wrapping_add(b).wrapping_add(c as u8);
        let carry = a & b | b & !r | !r & a;
        self.flags(&[(C, carry > 127), (H, carry & 8 != 0)]);
        self.result(r, (a & b & !r | !a & !b & r) > 127);
        r
    }
    fn sub(&mut self, a: u8, b: u8, c: Option<bool>) -> u8 {
        let r = a.wrapping_sub(b).wrapping_sub(c.unwrap_or(false) as u8);
        let (borrow, zero) = (!a & b | b & r | r & !a, self.flag(Z));
        self.flags(&[(C, borrow > 127), (H, borrow & 8 != 0)]);
        self.result(r, (a & !b & !r | !a & b & r) > 127);
        if c.is_some() { self.flags(&[(Z, r == 0 && zero)]) }
        r
    }
    fn skip(&mut self) {
        let next = self.word(self.pc);
        let long = next & 0xfc0f == 0x9000 || next & 0xfe0c == 0x940c;
        self.pc += 1 + long as usize;
        self.now += 1 + long as u64;
    }

    pub fn step(&mut self) {
        let op = self.word(self.pc);
        let at = self.pc;
        self.pc += 1;
        self.now += 1;
        let d = (op >> 4 & 31) as usize;
        let r = (op & 15 | op >> 5 & 16) as usize;
        let (dh, k) = (16 + (op >> 4 & 15) as usize, (op >> 4 & 0xf0 | op & 15) as u8);
        let (a, b) = (self.m[d], self.m[r]);
        match op >> 10 {
            0 => match op >> 8 {
                0 if op == 0 => {}
                1 => { let v = self.pair((op as usize & 15) * 2); self.set_pair((op as usize >> 4 & 15) * 2, v) }
                2 => { let v = self.m[dh] as i8 as i16 * self.m[16 + (op as usize & 15)] as i8 as i16; self.product(v as u16) }
                3 if op & 0x88 == 0 => { let v = self.m[16 + (op as usize >> 4 & 7)] as i8 as i16 * self.m[16 + (op as usize & 7)] as i16; self.product(v as u16) }
                _ => self.unknown(op, at),
            },
            1 => { let c = self.flag(C); self.sub(a, b, Some(c)); }
            2 => { let c = self.flag(C); self.m[d] = self.sub(a, b, Some(c)) }
            3 => self.m[d] = self.add(a, b, false),
            4 => if a == b { self.skip() },
            5 => { self.sub(a, b, None); }
            6 => self.m[d] = self.sub(a, b, None),
            7 => { let c = self.flag(C); self.m[d] = self.add(a, b, c) }
            8 => { self.m[d] = a & b; self.result(a & b, false) }
            9 => { self.m[d] = a ^ b; self.result(a ^ b, false) }
            10 => { self.m[d] = a | b; self.result(a | b, false) }
            11 => self.m[d] = b,
            12..=15 => { self.sub(self.m[dh], k, None); }
            16..=19 => { let c = self.flag(C); self.m[dh] = self.sub(self.m[dh], k, Some(c)) }
            20..=23 => self.m[dh] = self.sub(self.m[dh], k, None),
            24..=27 => { self.m[dh] |= k; self.result(self.m[dh], false) }
            28..=31 => { self.m[dh] &= k; self.result(self.m[dh], false) }
            32..=35 | 40..=43 => { // LDD and STD
                let q = op & 7 | op >> 7 & 0x18 | op >> 8 & 0x20;
                let to = (self.pair(if op & 8 != 0 { 28 } else { 30 }) + q) as usize;
                self.now += 1;
                if op & 0x200 != 0 { self.set(to, a) } else { self.m[d] = self.get(to) }
            }
            36 => self.memory(op, d),
            37 => self.other(op, d, at),
            38 => {
                let (io, bit) = (0x20 + (op as usize >> 3 & 31), 1u8 << (op & 7));
                match op >> 8 & 3 {
                    0 => { let v = if io == TIFR0 || io == TIFR1 { 0 } else { self.get(io) & !bit }; self.set(io, v); self.now += 1 }
                    2 => { let v = if io == TIFR0 || io == TIFR1 { bit } else { self.get(io) | bit }; self.set(io, v); self.now += 1 }
                    n => if (self.get(io) & bit != 0) == (n == 3) { self.skip() },
                }
            }
            39 => { self.product(a as u16 * b as u16) }
            44..=47 => {
                let io = 0x20 + (op & 15 | op >> 5 & 0x30) as usize;
                if op & 0x800 != 0 { self.set(io, a) } else { self.m[d] = self.get(io) }
            }
            48..=55 => { // RJMP and RCALL
                if op & 0x1000 != 0 { self.push_pc(self.pc); self.now += 1 }
                self.pc = (self.pc as i32 + (((op << 4) as i16) >> 4) as i32) as usize & 0x3fff;
                self.now += 1;
            }
            56..=59 => self.m[dh] = k,
            60 | 61 => if self.flag((op & 7) as u8) == (op & 0x400 == 0) {
                self.pc = (self.pc as i32 + (((op << 6) as i16) >> 9) as i32) as usize & 0x3fff;
                self.now += 1;
            },
            _ => {
                let bit = (op & 7) as u8;
                match op >> 9 & 3 {
                    0 => self.m[d] = a & !(1 << bit) | (self.flag(T) as u8) << bit,
                    1 => self.flags(&[(T, a >> bit & 1 == 1)]),
                    n => if (a >> bit & 1 == 1) == (n == 3) { self.skip() },
                }
            }
        }
        self.parts();
    }
    fn unknown(&self, op: u16, at: usize) { panic!("unknown instruction {op:#06x} at {:#x}", at * 2) }
    fn product(&mut self, v: u16) {
        self.set_pair(0, v);
        self.flags(&[(C, v > 0x7fff), (Z, v == 0)]);
        self.now += 1;
    }

    fn memory(&mut self, op: u16, d: usize) {
        let (store, mode) = (op & 0x200 != 0, op & 15);
        self.now += 1;
        let reg = match mode { 1 | 2 | 4 | 5 => 30, 9 | 10 => 28, 12..=14 => 26, _ => 0 };
        let mut to = if reg > 0 { self.pair(reg) } else { 0 };
        match mode {
            0 => { to = self.word(self.pc); self.pc += 1 }
            2 | 10 | 14 => { to = to.wrapping_sub(1); self.set_pair(reg, to) }
            15 => { if store { self.push(self.m[d]) } else { self.m[d] = self.pop() } return }
            4 | 5 if !store => {
                self.m[d] = self.flash[to as usize & 0x7fff];
                if mode == 5 { self.set_pair(30, to + 1) }
                self.now += 1;
                return;
            }
            1 | 9 | 12 | 13 => {}
            _ => panic!("unknown instruction {op:#06x}"),
        }
        if store { self.set(to as usize, self.m[d]) } else { let v = self.get(to as usize); self.m[d] = v }
        if matches!(mode, 1 | 9 | 13) { self.set_pair(reg, to.wrapping_add(1)) }
    }

    fn other(&mut self, op: u16, d: usize, at: usize) {
        if op & 0x200 != 0 { // ADIW and SBIW
            let (reg, k) = (24 + (op as usize >> 4 & 3) * 2, op & 15 | op >> 2 & 0x30);
            let a = self.pair(reg);
            let minus = op & 0x100 != 0;
            let r = if minus { a.wrapping_sub(k) } else { a.wrapping_add(k) };
            self.set_pair(reg, r);
            let (n, was) = (r > 0x7fff, a > 0x7fff);
            let v = if minus { was && !n } else { !was && n };
            let c = if minus { n && !was } else { !n && was };
            self.flags(&[(N, n), (V, v), (S, n != v), (Z, r == 0), (C, c)]);
            self.now += 1;
            return;
        }
        let a = self.m[d];
        match op & 15 {
            0 => { self.m[d] = !a; self.result(!a, false); self.flags(&[(C, true)]) }
            1 => self.m[d] = self.sub(0, a, None),
            2 => self.m[d] = a.rotate_left(4),
            3 => { let r = a.wrapping_add(1); self.m[d] = r; self.result(r, r == 0x80) }
            5..=7 => {
                let top = match op & 15 { 5 => a & 0x80, 6 => 0, _ => (self.flag(C) as u8) << 7 };
                let (r, c) = (a >> 1 | top, a & 1 == 1);
                self.m[d] = r;
                self.result(r, (r > 127) != c);
                self.flags(&[(C, c)]);
            }
            10 => { let r = a.wrapping_sub(1); self.m[d] = r; self.result(r, r == 0x7f) }
            8 => match op {
                0x9508 | 0x9518 => {
                    self.pc = self.pop_pc();
                    if op == 0x9518 { self.m[SREG] |= 0x80 }
                    self.now += 3;
                }
                0x95a8 => self.dog = self.now,
                0x95c8 => { self.m[0] = self.flash[self.pair(30) as usize & 0x7fff]; self.now += 2 }
                0x95e8 => self.write_flash(),
                0x9588 => {}
                _ if op < 0x9500 => self.flags(&[((op >> 4 & 7) as u8, op & 0x80 == 0)]),
                _ => self.unknown(op, at),
            },
            9 if op & 0xfeff == 0x9409 => {
                if op & 0x100 != 0 { self.push_pc(self.pc) }
                self.pc = self.pair(30) as usize;
                self.now += 1;
            }
            12..=15 => {
                let to = self.word(self.pc) as usize;
                self.pc += 1;
                if op & 2 != 0 { self.push_pc(self.pc); self.now += 1 }
                self.pc = to & 0x3fff;
                self.now += 2;
            }
            _ => self.unknown(op, at),
        }
    }
    fn write_flash(&mut self) {
        let to = self.pair(30) as usize & 0x7fff;
        let page = to & !127;
        match self.m[SPMCSR] & 0x1f {
            0x01 => { let (low, high) = (self.m[0], self.m[1]); let i = to & 126; (self.page[i], self.page[i + 1]) = (low, high) }
            0x03 => self.flash[page..page + 128].fill(0xff),
            0x05 => { for i in 0..128 { self.flash[page + i] &= self.page[i] } self.page = [0xff; 128] }
            _ => {}
        }
        self.m[SPMCSR] = 0;
    }
}

impl Read for Uno {
    fn read(&mut self, to: &mut [u8]) -> io::Result<usize> {
        let end = self.now + HZ / 1000 * PATIENCE as u64;
        loop {
            let there = self.going.iter().take(to.len()).take_while(|g| g.0 <= self.now).count();
            if there > 0 {
                for (to, (_, b)) in to.iter_mut().zip(self.going.drain(..there)) { *to = b }
                return Ok(there);
            }
            if self.now >= end { return Ok(0) }
            self.step();
        }
    }
}
impl Write for Uno {
    fn write(&mut self, from: &[u8]) -> io::Result<usize> {
        let mut at = self.coming.back().map_or(self.now, |c| c.0.max(self.now));
        for b in from { at += HZ * 10 / self.baud as u64; self.coming.push_back((at, *b)) }
        Ok(from.len())
    }
    fn flush(&mut self) -> io::Result<()> { Ok(()) }
}
impl Port for Uno {
    fn restart(&mut self) {
        self.coming.clear();
        self.reset(2);
        self.wait(0.1);
    }
}
