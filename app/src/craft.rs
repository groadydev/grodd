//! What the Minecraft mod tells. It sends a line of text to this PC itself, so it does
//! not matter where the game is or what started it. Nothing from outside gets in here.
use crate::App;
use std::{net::UdpSocket, thread::sleep, time::Duration};

/// Set in mods/minecraft/src/grodd/Grodd.java.
const PORT: u16 = 47326;
/// It says something every second, so after this many it is gone.
pub const GONE: f64 = 4.0;

#[derive(Clone, Copy, Default, PartialEq, Debug)]
pub struct Craft { pub fps: Option<i32>, pub health: Option<u8>, pub dead: bool, pub night: bool, pub creeper: bool }

fn read(text: &str) -> Option<Craft> {
    let mut c = Craft::default();
    for (key, value) in text.strip_prefix("grodd ")?.split(' ').filter_map(|p| p.split_once('=')) {
        match key {
            "fps" => c.fps = value.parse().ok().filter(|n| (0..10_000).contains(n)),
            "health" => c.health = value.parse().ok().filter(|n| *n <= 20),
            "dead" => c.dead = value == "1",
            "night" => c.night = value == "1",
            "creeper" => c.creeper = value == "1",
            _ => {}
        }
    }
    Some(c)
}

pub fn run(app: &App) {
    loop {
        if let Ok(from) = UdpSocket::bind(("127.0.0.1", PORT)) {
            let mut text = [0; 512];
            while let Ok((n, _)) = from.recv_from(&mut text) {
                let Some(c) = std::str::from_utf8(&text[..n]).ok().and_then(read) else { continue };
                let old = app.craft.lock().unwrap().replace((c, app.now()));
                if old.is_none_or(|o| Craft { fps: c.fps, ..o.0 } != c) { app.wake() }
            }
        }
        sleep(Duration::from_secs(10)); // another copy of Grodd has it
    }
}

#[cfg(test)]
#[test]
fn reads_what_the_mod_sends() {
    assert_eq!(read("grodd fps=118 health=5 dead=0 night=1 creeper=1"), Some(Craft { fps: Some(118), health: Some(5), dead: false, night: true, creeper: true }));
    assert_eq!(read("grodd fps=60"), Some(Craft { fps: Some(60), ..Craft::default() }), "in the menus");
    assert_eq!(read("grodd fps=- health=900 more=x what"), Some(Craft::default()));
    assert_eq!(read("something else"), None);
}
