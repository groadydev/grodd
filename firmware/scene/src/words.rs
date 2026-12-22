//! Breaking text into lines, without a heap.
use crate::frame::text_width;
use crate::BUBBLE;

pub const TITLE_MAX: usize = 96;
const LINES_MAX: usize = TITLE_MAX / 2;
const MISSION_WIDTH: i32 = 70;
const MISSION_ROWS: usize = 4;

/// Lines stored one after another.
pub struct Lines {
    text: [u8; TITLE_MAX + 8],
    ends: [u8; LINES_MAX],
    count: usize,
}

impl Lines {
    fn new() -> Self {
        Lines { text: [0; TITLE_MAX + 8], ends: [0; LINES_MAX], count: 0 }
    }
    pub fn len(&self) -> usize {
        self.count
    }
    fn end(&self) -> usize {
        if self.count == 0 { 0 } else { self.ends[self.count - 1] as usize }
    }
    fn get(&self, i: usize) -> &[u8] {
        let from = if i == 0 { 0 } else { self.ends[i - 1] as usize };
        &self.text[from..self.ends[i] as usize]
    }
    pub fn iter(&self) -> impl Iterator<Item = &[u8]> {
        (0..self.count).map(|i| self.get(i))
    }
    /// Adds bytes to the last line, as far as they fit.
    fn extend(&mut self, bytes: &[u8]) {
        let at = self.end();
        let n = bytes.len().min(self.text.len() - at);
        self.text[at..at + n].copy_from_slice(&bytes[..n]);
        self.ends[self.count - 1] = (at + n) as u8;
    }
    fn push(&mut self, bytes: &[u8]) {
        if self.count == LINES_MAX { return }
        self.ends[self.count] = self.end() as u8;
        self.count += 1;
        self.extend(bytes);
    }
    /// Adds a word on the last line if it fits there.
    fn join(&mut self, word: &[u8], width: i32) -> bool {
        if self.count == 0 { return false }
        let fits = text_width(self.get(self.count - 1)) + 1 + text_width(b" ") + 1 + text_width(word) <= width;
        if fits {
            self.extend(b" ");
            self.extend(word);
        }
        fits
    }
    /// Adds a line shortened to end in "...".
    fn push_cut(&mut self, mut text: &[u8]) {
        while text_width(text) + 1 + text_width(b"...") > MISSION_WIDTH { text = &text[..text.len() - 1] }
        self.push(text.trim_ascii_end());
        self.extend(b"...");
    }
}

fn words(text: &[u8]) -> impl Iterator<Item = &[u8]> {
    text.split(|&c| c == b' ').filter(|w| !w.is_empty())
}

pub fn wrap(text: &[u8]) -> Lines {
    let mut lines = Lines::new();
    for word in words(text) {
        if !lines.join(word, BUBBLE) { lines.push(word) }
    }
    lines
}

pub fn mission_lines(title: &[u8]) -> Lines {
    let mut lines = Lines::new();
    for word in words(&title[..title.len().min(TITLE_MAX)]) {
        if lines.join(word, MISSION_WIDTH) { continue }
        if text_width(word) <= MISSION_WIDTH { lines.push(word) } else { lines.push_cut(word) }
    }
    if lines.len() <= MISSION_ROWS { return lines }
    let mut short = Lines::new();
    for i in 0..MISSION_ROWS - 1 { short.push(lines.get(i)) }
    let mut rest = Lines::new();
    rest.push(lines.get(MISSION_ROWS - 1));
    for i in MISSION_ROWS..lines.len() { rest.extend(b" "); rest.extend(lines.get(i)) }
    short.push_cut(rest.get(0));
    short
}
