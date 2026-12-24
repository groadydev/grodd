//! What makes sound and what listens, from PulseAudio, or PipeWire which speaks the same
//! language. Its own program `pactl` tells when something changed, so nothing has to be
//! asked in between.
use crate::unix::output;
use serde_json::Value;
use std::{io::{BufRead, BufReader}, os::unix::process::CommandExt, process::{Child, Command, Stdio}, sync::{atomic::{AtomicU64, Ordering::Relaxed}, Mutex, Once}, thread::{sleep, spawn}, time::{Duration, Instant}};

/// Something that plays or listens.
#[derive(Clone, PartialEq, Debug)]
pub struct Stream { pub index: u64, pub exe: String, pub process: u32, /** Not stopped, and not muted. */ pub open: bool, pub muted: bool }

/// A helper that ends when this program does.
pub fn helper(program: &str, with: &[&str]) -> std::io::Result<Child> {
    let mut c = Command::new(program);
    c.args(with).env("LC_ALL", "C").stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::null());
    let own = std::process::id();
    unsafe { c.pre_exec(move || { libc::prctl(libc::PR_SET_PDEATHSIG, libc::SIGTERM); if libc::getppid() as u32 != own { libc::_exit(1) } Ok(()) }); }
    c.spawn()
}

static CHANGES: AtomicU64 = AtomicU64::new(1);
/// Counts up each time that something starts or stops.
fn changes() -> u64 {
    static START: Once = Once::new();
    START.call_once(|| { spawn(|| loop {
        if let Ok(mut c) = helper("pactl", &["subscribe"]) {
            CHANGES.fetch_add(1, Relaxed);
            for line in BufReader::new(c.stdout.take().unwrap()).lines().map_while(Result::ok) {
                if line.contains("sink-input") || line.contains("source-output") || line.contains("on source ") { CHANGES.fetch_add(1, Relaxed); }
            }
            let _ = c.wait();
        }
        sleep(Duration::from_secs(5));
    }); });
    CHANGES.load(Relaxed)
}

type Kept = Option<(u64, Instant, Vec<Stream>)>;
fn list(what: &str, kept: &Mutex<Kept>) -> Vec<Stream> {
    let now = changes();
    let mut kept = kept.lock().unwrap();
    // Once in a while anyway, in case it was missed.
    if let Some((_, _, all)) = kept.as_ref().filter(|k| k.0 == now && k.1.elapsed() < Duration::from_secs(20)) { return all.clone() }
    let all = output("pactl", &["--format=json", "list", what]).map_or(Vec::new(), |t| read(&String::from_utf8_lossy(&t)));
    *kept = Some((now, Instant::now(), all.clone()));
    all
}
/// Everything that plays, and everything that listens.
pub fn playing() -> Vec<Stream> { static KEPT: Mutex<Kept> = Mutex::new(None); list("sink-inputs", &KEPT) }
pub fn listening() -> Vec<Stream> { static KEPT: Mutex<Kept> = Mutex::new(None); list("source-outputs", &KEPT) }

fn read(text: &str) -> Vec<Stream> {
    let Ok(all) = serde_json::from_str::<Value>(text) else { return Vec::new() };
    all.as_array().into_iter().flatten().filter_map(|s| {
        let about = |key: &str| s["properties"][key].as_str().filter(|t| !t.is_empty());
        let exe = about("application.process.binary").or(about("application.name"))?.to_string();
        let exe = exe.rsplit('/').next().unwrap_or(&exe).to_string();
        let (stopped, muted) = (s["corked"] == true, s["mute"] == true);
        Some(Stream { index: s["index"].as_u64()?, exe, process: about("application.process.id").and_then(|p| p.parse().ok()).unwrap_or(0), open: !stopped && !muted, muted: muted && !stopped })
    }).collect()
}

#[cfg(test)]
#[test]
fn reads_the_list() {
    let all = read(r#"[{"index":7,"corked":false,"mute":false,"properties":{"application.name":"Spotify","application.process.id":"42","application.process.binary":"spotify"}},
        {"index":8,"corked":true,"mute":false,"properties":{"application.name":"Firefox","application.process.binary":"/usr/lib/firefox"}}, {"index":9,"properties":{}}]"#);
    assert_eq!(all, [Stream { index: 7, exe: "spotify".into(), process: 42, open: true, muted: false }, Stream { index: 8, exe: "firefox".into(), process: 0, open: false, muted: false }]);
    assert!(read("").is_empty());
}
