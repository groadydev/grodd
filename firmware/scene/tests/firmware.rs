//! What the firmware does apart from drawing. Run: cargo test
use embedded_hal::i2c::{ErrorKind, ErrorType, I2c, NoAcknowledgeSource, Operation};
use scene::display::Display;
use scene::{render, Companion, Cover, Data, Frame, Info, Look, Scene, Song};
use std::{cell::RefCell, rc::Rc};

const PLAIN: Look = Look { brightness: 100, flip: false, invert: false, off: false };

fn tell(c: &mut Companion, line: &str, now: i64) {
    c.hear(line.as_bytes(), now);
}
/// The companion right after a scene began at 3400, once it has heard a line.
fn after(line: &str, t: i64) -> Frame {
    let mut c = Companion::new(0);
    for l in line.split('\n') { tell(&mut c, l, 100) }
    c.show(3400, 0);
    for l in line.split('\n') { tell(&mut c, l, t) }
    c.show(t, 0)
}

#[test]
fn reads_messages() {
    let same = |line: &str, d: Data| after(line, 4000).rows == render(Scene::Gta, None, 4000, 600, 0, &d).rows;
    let base = Data::default();
    assert!(same("companion\tgta\t3\t0\t4\tA b\r", Data { wanted: Some(3), profile: Some(4), mission: b"A b", ..base }));
    assert!(same("companion\tgta\t-\t0\t-\t", base));
    assert!(same("companion\tgta\t9\t0\t7\t", base), "out of range is unknown");
    assert!(same(&format!("companion\tgta\t1\t0\t-\t{}", "x".repeat(150)), Data { wanted: Some(1), mission: &[b'x'; 96], ..base }));
    let calm = render(Scene::Calm, None, 4000, 600, 0, &base).rows;
    for bad in ["", "companion", "companion\tgta", "companion\tnope\t1\t0\t-\t", "hello\tgta\t1\t0\t-\t", "\u{fffe}\t\t"] {
        assert!(after(bad, 4000).rows == calm, "{bad:?}");
    }
    let mut c = Companion::new(0);
    c.hear(b"companion\tgta\xff\xfe\t1", 0);
}

#[test]
fn wears_themes() {
    use scene::themes::{Air, Theme};
    let plain = after("companion\tcalm\t-\t0\t-\t", 4000).rows;
    let mut seen = vec![plain];
    for name in Theme::names() {
        let rows = after(&format!("theme\t{name}\ncompanion\tcalm\t-\t0\t-\t"), 4000).rows;
        assert!(rows == render(Scene::Calm, None, 4000, 600, 0, &Data { theme: Theme::from_name(name), air: Air::choose("", Theme::from_name(name)), ..Data::default() }).rows);
        assert!(Theme::from_name(name).is_some_and(|t| Air::names().any(|a| a == t.air)));
        assert!(!seen.contains(&rows), "{name} looks like another");
        seen.push(rows);
    }
    // Weather of its own, with a theme and without.
    let look = |line: &str| after(&format!("{line}\ncompanion\tcalm\t-\t0\t-\t"), 4000).rows;
    assert!(look("theme\t\train") != plain && look("theme\twinter\train") != look("theme\twinter\t"));
    assert!(look("theme\twinter\tnone") != look("theme\twinter\t") && look("theme\t\tnone") == plain);
    for off in ["theme\t", "theme\tnope"] { assert!(after(&format!("theme\twinter\n{off}\ncompanion\tcalm\t-\t0\t-\t"), 4000).rows == plain) }
}

#[test]
fn uses_what_the_app_sends() {
    let info = "info\t 7:08\tTue 22 Dec\t-3\train\t18:42\t25\t2/4\tDrink water";
    let i = Info { time: b" 7:08", date: b"Tue 22 Dec", temp: b"-3", sky: scene::Sky::Rain, left: b"18:42", done: 25, round: b"2/4", note: b"Drink water" };
    for (name, scene) in [("clock", Scene::Clock), ("weather", Scene::Weather), ("focus", Scene::Focus), ("message", Scene::Message)] {
        let f = after(&format!("{info}\ncompanion\t{name}\t-\t0\t-\t"), 6000);
        assert!(f.rows == render(scene, None, 6000, 2600, 0, &Data { info: i, ..Data::default() }).rows, "{name}");
    }
    let f = after("talk\t12\tBo\tHi\ncompanion\tgta\t-\t0\t-\t", 8000);
    assert!(f.rows == render(Scene::Gta, None, 8000, 4600, 0, &Data { every: 12_000, who: b"Bo", say: b"Hi", ..Data::default() }).rows);
    let f = after("talk\t0\t\t\ncompanion\tgta\t-\t0\t-\t", 8000);
    assert!(f.rows == render(Scene::Gta, None, 8000, 4600, 0, &Data { every: 0, ..Data::default() }).rows, "quiet");
    let mut c = Companion::new(0);
    tell(&mut c, "look\t7\t1\t0\t1\t0", 0);
    assert_eq!(c.look(0), Look { brightness: 7, flip: true, invert: false, off: true });
}

#[test]
fn finishes_a_line_before_the_next() {
    let mut c = Companion::new(0);
    tell(&mut c, "companion\tgta\t-\t0\t-\t", 0);
    tell(&mut c, "talk\t12\t\tOne", 0);
    c.show(3400, 0);
    let said = |t: i64, say: &'static [u8]| render(Scene::Gta, None, t, t - 3400, 0, &Data { every: 12_000, say, ..Data::default() }).rows;
    c.show(7000, 0);
    tell(&mut c, "talk\t12\t\tTwo", 7100);
    assert!(c.show(8000, 0).rows == said(8000, b"One"));
    tell(&mut c, "talk\t12\t\tTwo", 12000);
    c.show(12_000, 0);
    tell(&mut c, "talk\t12\t\tTwo", 20000);
    assert!(c.show(20_000, 0).rows == said(20_000, b"Two"));
}

#[test]
fn wakes_up_then_follows_the_pc() {
    let mut c = Companion::new(0);
    tell(&mut c, "companion\tgta\t2\t0\t0\tFirst job", 100);
    assert!(c.show(3000, 0).rows == render(Scene::Boot, None, 3000, 3000, 0, &Data::default()).rows, "the wake-up plays to the end");
    c.show(3400, 0);
    let job = Data { wanted: Some(2), mission: b"First job", profile: Some(0), ..Data::default() };
    tell(&mut c, "companion\tgta\t2\t0\t0\tFirst job", 4300);
    assert!(c.show(4400, 0).rows == render(Scene::Gta, None, 4400, 1000, 0, &job).rows, "a job already going on is not announced");
    tell(&mut c, "companion\tgta\t2\t0\t0\tSecond job", 5000);
    let fresh = Data { mission: b"Second job", mission_age: 1000, ..job };
    assert!(c.show(6000, 0).rows == render(Scene::Gta, None, 6000, 2600, 0, &fresh).rows, "a new one is");
    tell(&mut c, "companion\tgta\t2\t1\t0\tSecond job", 6100);
    let dead = Data { dead: true, dead_age: 900, mission_age: 2000, ..fresh };
    assert!(c.show(7000, 0).rows == render(Scene::Gta, None, 7000, 3600, 0, &dead).rows, "dying plays from its start");
}

#[test]
fn sleeps_when_there_is_no_pc() {
    let mut c = Companion::new(0);
    tell(&mut c, "companion\tminecraft\t-\t0\t-\t", 0);
    c.show(4000, 5);
    assert!(c.show(9900, 5).rows == render(Scene::Minecraft, None, 9900, 5900, 5, &Data::default()).rows, "waits a bit first");
    c.show(10_500, 5);
    assert!(c.show(12_000, 5).rows == render(Scene::Alone, Some(Scene::Minecraft), 12_000, 1500, 5, &Data::default()).rows);
    assert!(!c.look(500_000).off && c.look(601_000).off, "dark when the PC has been off for a while");
    tell(&mut c, "companion\tcalm\t-\t0\t-\t", 700_000);
    assert!(!c.look(700_000).off);
    c.show(700_000, 5);
    assert!(c.show(701_000, 5).rows == render(Scene::Calm, Some(Scene::Alone), 701_000, 1000, 5, &Data::default()).rows, "and wakes up");
    // The same when there never was one.
    let mut c = Companion::new(50_000);
    c.show(53_400, 5);
    assert!(c.show(59_000, 5).rows == render(Scene::Calm, None, 59_000, 5600, 5, &Data::default()).rows);
    c.show(60_500, 5);
    assert!(c.show(62_000, 5).rows == render(Scene::Alone, Some(Scene::Calm), 62_000, 1500, 5, &Data::default()).rows);
    assert!(!c.look(600_000).off && c.look(651_000).off);
}

#[test]
fn draws_anything_without_crashing() {
    let title = |n: usize| "Ww i. ~!".bytes().cycle().take(n).map(char::from).collect::<String>();
    for scene in ["gta", "cyberpunk", "minecraft", "love", "music", "player", "controller", "keyboard", "clock", "weather", "focus", "message"] {
        for n in 0..=100 {
            let mut c = Companion::new(0);
            c.show(3400, n as u32);
            tell(&mut c, &format!("companion\t{scene}\t6\t0\t{}\t", n % 5), 3500);
            c.show(3500, u32::MAX);
            let x = title(n);
            tell(&mut c, &format!("talk\t{n}\t{x}\t{x}"), 3550);
            tell(&mut c, &format!("info\t{x}\t{x}\t{x}\tsun\t{x}\t{n}\t{x}\t{x}"), 3550);
            tell(&mut c, &format!("song\t{x}\t{x}\t{}\t{}\t{}", n * 9999, n * n * 9999, n % 2), 3550);
            tell(&mut c, &format!("cover\t{n}\t{}", "f".repeat(n * 7)), 3550);
            tell(&mut c, &format!("companion\t{scene}\t6\t0\t{}\t{}", n % 5, title(n)), 3600);
            // far ahead too: a month of running
            for t in (3600..9000).step_by(600).chain([2_600_000_000]) { c.show(t, 0); }
        }
    }
}

/// A pretend SSD1306 that can be unplugged.
#[derive(Default)]
struct Panel { address: u8, plugged: bool, on: bool, ready: bool, page: usize, column: usize, looks: Vec<Vec<u8>>, memory: Vec<[u8; 128]>, writes: usize }
struct Bus(Rc<RefCell<Panel>>);
impl ErrorType for Bus { type Error = ErrorKind; }
impl I2c for Bus {
    fn transaction(&mut self, address: u8, operations: &mut [Operation<'_>]) -> Result<(), ErrorKind> {
        let mut p = self.0.borrow_mut();
        if !p.plugged || address != p.address { return Err(ErrorKind::NoAcknowledge(NoAcknowledgeSource::Address)) }
        p.writes += 1;
        for operation in operations {
            let Operation::Write(bytes) = operation else { panic!("only writes") };
            match (bytes[0], bytes.len()) {
                (0x40, _) => for &b in &bytes[1..] {
                    assert!(p.ready, "pixels before setup");
                    let (page, column) = (p.page, p.column);
                    p.memory[page][column] = b;
                    p.column += 1;
                },
                (0x00, 4) => {
                    p.page = (bytes[1] - 0xb0) as usize;
                    p.column = (bytes[2] | (bytes[3] & 15) << 4) as usize;
                }
                (0x00, 2) => { assert!(bytes[1] | 1 == 0xaf); p.on = bytes[1] == 0xaf }
                (0x00, 6) => p.looks.push(bytes[1..].to_vec()),
                (0x00, _) => { assert!(bytes.contains(&0x8d)); p.ready = true; p.on = false }
                other => panic!("{other:?}"),
            }
        }
        Ok(())
    }
}

#[test]
fn display_shows_the_frame() {
    for address in [0x3c, 0x3d] {
        let panel = Rc::new(RefCell::new(Panel { address, memory: vec![[0xaa; 128]; 8], ..Panel::default() }));
        let mut display = Display::new(Bus(panel.clone()));
        let frame = |t| render(Scene::Gta, None, t, t, 0, &Data::default());
        let same = |f: &Frame| (0..64).all(|y| (0..128).all(|x| (panel.borrow().memory[y / 8][x] >> (y % 8) & 1 == 1) == (f.rows[y] >> x & 1 == 1)));
        assert!(display.show(&frame(0), PLAIN).is_err(), "no display yet");
        panel.borrow_mut().plugged = true;
        for t in [0, 400, 3000] {
            assert!(display.show(&frame(t), PLAIN).is_ok() && same(&frame(t)) && panel.borrow().on);
        }
        let before = panel.borrow().writes;
        display.show(&frame(3000), PLAIN).unwrap();
        assert_eq!(panel.borrow().writes, before, "nothing changed, nothing sent");
        display.show(&frame(3000), Look { brightness: 1, off: true, ..PLAIN }).unwrap();
        assert!(!panel.borrow().on);
        for row in panel.borrow_mut().memory.iter_mut() { row.fill(0xaa) }
        display.show(&frame(3000), Look { flip: true, invert: true, ..PLAIN }).unwrap();
        assert!(panel.borrow().on && same(&frame(3000)), "turning it sends everything again");
        assert_eq!(panel.borrow().looks, [[0xa1, 0xc8, 0xa6, 0x81, 100], [0xa1, 0xc8, 0xa6, 0x81, 1], [0xa0, 0xc0, 0xa7, 0x81, 100]]);
        panel.borrow_mut().plugged = false;
        assert!(display.show(&frame(0), PLAIN).is_err());
        *panel.borrow_mut() = Panel { address, plugged: true, memory: vec![[0xaa; 128]; 8], ..Panel::default() };
        assert!(display.show(&frame(0), PLAIN).is_ok() && same(&frame(0)) && panel.borrow().on, "comes back by itself");
    }
}

#[test]
fn knows_if_the_pc_hears_the_button() {
    let mut c = Companion::new(0);
    assert!(!c.connected(100));
    c.hear(b"nonsense", 200);
    assert!(!c.connected(200));
    c.hear(b"companion\tcalm\t-\t0\t-\t", 1000);
    assert!(c.connected(3900) && !c.connected(4000));
}

#[test]
fn nods_on_the_beat() {
    let mut c = Companion::new(0);
    tell(&mut c, "companion\tmusic\t-\t0\t-\t", 100);
    c.show(3400, 0);
    tell(&mut c, "beat\t120\t500", 5000);
    let want = |t, beat, period| render(Scene::Music, None, t, t - 3400, 0, &Data { beat, period, ..Data::default() }).rows;
    assert!(c.show(5120, 0).rows == want(5120, 0, 500));
    assert!(c.show(5000, 0).rows == want(5000, 380, 500), "before the beat it counts from the one before");
    assert!(c.show(6700, 0).rows == want(6700, 80, 500), "it goes on by itself between messages");
    assert!(want(6700, 0, 500) != want(6700, 250, 500));
    let with = |c: &mut Companion, line| { tell(c, line, 6000); c.show(6000, 0).rows };
    assert!(with(&mut c, "beat\t0\t500\t1\tkanye") != with(&mut c, "beat\t0\t500"), "a look comes and goes");
    assert!(with(&mut c, "beat\t0\t500\t1\tnew") == with(&mut c, "beat\t0\t500"), "one it does not know is no problem");
    for unknown in ["beat\t0\t0", "beat\tx\t-5", "beat\t99999999999\t99999999999"] {
        tell(&mut c, unknown, 7000);
        assert!(c.show(7100, 0).rows == want(7100, 0, 0), "{unknown}");
    }
}

#[test]
fn plays_the_song() {
    let mut c = Companion::new(0);
    let cover: Cover = std::array::from_fn(|y| (y as u64 * 0x1234567) & 0xfff_ffff_ffff);
    let send = |c: &mut Companion, song: &str, now| {
        tell(c, song, now);
        for (rows, i) in cover.chunks(11).zip(0..) { tell(c, &format!("cover\t{}\t{}", i * 11, rows.iter().map(|r| format!("{r:011x}")).collect::<String>()), now) }
        tell(c, "companion\tplayer\t-\t0\t-\t", now);
    };
    send(&mut c, "song\tA song\tSomeone\t61000\t200000\t0", 100);
    c.show(3400, 0);
    send(&mut c, "song\tA song\tSomeone\t61000\t200000\t0", 5000);
    let song = Song { title: b"A song", artist: b"Someone", pos: 63000, length: 200_000, paused: false, cover: Some(&cover) };
    let want = |t, song| render(Scene::Player, None, t, t - 3400, 0, &Data { song, ..Data::default() }).rows;
    assert!(c.show(7000, 0).rows == want(7000, song), "it goes on by itself between messages");
    send(&mut c, "song\tA song\tSomeone\t64000\t200000\t1", 7000);
    assert!(c.show(7900, 0).rows == want(7900, Song { pos: 64000, paused: true, ..song }), "and not when paused");
    tell(&mut c, "cover\t0\t", 8000);
    assert!(c.show(8000, 0).rows == want(8000, Song { pos: 64000, paused: true, cover: None, ..song }));
    tell(&mut c, "song\t\t\t0\t0\t1", 8000);
    assert!(c.show(8000, 0).rows == want(8000, Song::default()));
}
