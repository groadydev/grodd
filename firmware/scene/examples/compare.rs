//! Reads test cases from tools/firmware-test.js and compares every frame.
use scene::themes::{Air, Theme};
use scene::{render, Cover, Craft, Crowd, Data, Info, Pc, Scene, Sky, Song};
use std::io::BufRead;

fn main() {
    let (mut frames, mut bad) = (0, 0);
    for line in std::io::stdin().lock().lines().map(Result::unwrap) {
        let p: Vec<&str> = line.split('\t').collect();
        let int = |i: usize| p[i].parse::<i64>().unwrap();
        let opt = |i: usize| p[i].parse::<u8>().ok();
        let cover: Option<Cover> = (p[31] != "-").then(|| std::array::from_fn(|y| u64::from_str_radix(&p[31][y * 11..y * 11 + 11], 16).unwrap()));
        // cpu, its temperature, gpu, its temperature, memory, fps, notice, call, muted, health, night, creeper, craft age
        let x: Vec<&str> = p[34].split('|').collect();
        let n = |i: usize| x[i].parse::<i32>().ok();
        let d = Data {
            pc: Pc { cpu: n(0).unwrap(), cpu_temp: n(1), gpu: n(2), gpu_temp: n(3), memory: n(4).unwrap(), fps: n(5) }, notice: x[6].as_bytes(), call: x[7] == "1", muted: x[8] == "1",
            craft: Craft { health: n(9), night: x[10] == "1", creeper: x[11] == "1" }, craft_age: x[12].parse().unwrap(),
            song: Song { title: p[26].as_bytes(), artist: p[27].as_bytes(), pos: int(28), length: int(29), paused: p[30] == "1", cover: cover.as_ref() },
            wanted: opt(5), dead: p[6] == "1", dead_age: int(7), profile: opt(8), profile_age: int(9),
            mission: p[10].as_bytes(), mission_age: int(11),
            beat: int(23), period: int(24), dress: Crowd::from_names(p[25]), theme: Theme::from_name(p[32]), air: Air::choose(p[33], Theme::from_name(p[32])), every: int(12), who: p[13].as_bytes(), say: p[14].as_bytes(),
            info: Info {
                time: p[15].as_bytes(), date: p[16].as_bytes(), temp: p[17].as_bytes(), sky: Sky::from_name(p[18]).unwrap(),
                left: p[19].as_bytes(), done: int(20) as i32, round: p[21].as_bytes(), note: p[22].as_bytes(),
            },
        };
        let f = render(Scene::from_name(p[0]).unwrap(), Scene::from_name(p[1]), int(2), int(3), int(4), &d);
        let mut hash = 0xcbf29ce484222325u64;
        for byte in (0..8).flat_map(|i| f.page(i)) { hash = (hash ^ byte as u64).wrapping_mul(0x100000001b3) }
        frames += 1;
        if format!("{hash:016x}") != p[35] {
            bad += 1;
            if bad <= 12 { println!("DIFFERENT {} {}", p[..31].join(" "), p[32..35].join(" ")) }
        }
    }
    println!("{}: {frames} frames, {bad} different", if bad == 0 && frames > 0 { "OK" } else { "FAIL" });
    std::process::exit((bad > 0 || frames == 0) as i32);
}
