//! The graphics card, from the files Linux has about it.
pub use crate::unix::health::{allow, stop, Frames, Meter};
use crate::unix::output;
use std::{fs, path::PathBuf};

/// AMD tells in a file, NVIDIA has a program, and a Raspberry Pi tells how long it worked.
pub enum Gpu { Amd(PathBuf), Nvidia, Pi(PathBuf, Option<(u64, u64)>), None }
impl Default for Gpu {
    fn default() -> Gpu {
        let cards = || fs::read_dir("/sys/class/drm").into_iter().flatten().flatten().map(|e| e.path().join("device"));
        // The one with the most memory of its own, if there are more.
        let own = |p: &PathBuf| fs::read_to_string(p.join("mem_info_vram_total")).ok().and_then(|t| t.trim().parse::<u64>().ok()).unwrap_or(0);
        if std::path::Path::new("/proc/driver/nvidia/version").exists() { return Gpu::Nvidia }
        if let Some(card) = cards().filter(|p| p.join("gpu_busy_percent").is_file()).max_by_key(own) { return Gpu::Amd(card) }
        match cards().map(|p| p.join("gpu_stats")).find(|p| p.is_file()) { Some(file) => Gpu::Pi(file, None), None => Gpu::None }
    }
}
impl Gpu {
    /// How busy it is, and how warm.
    pub fn look(&mut self) -> (Option<i32>, Option<i32>) {
        let number = |p: PathBuf| fs::read_to_string(p).ok()?.trim().parse::<i32>().ok();
        match self {
            Gpu::None => (None, None),
            Gpu::Nvidia => output("nvidia-smi", &["--query-gpu=utilization.gpu,temperature.gpu", "--format=csv,noheader,nounits"]).map_or((None, None), |t| nvidia(&String::from_utf8_lossy(&t))),
            Gpu::Amd(card) => {
                let temp = fs::read_dir(card.join("hwmon")).into_iter().flatten().flatten().find_map(|e| number(e.path().join("temp1_input"))).map(|t| (t + 500) / 1000);
                (number(card.join("gpu_busy_percent")), temp.filter(|t| (1..150).contains(t)))
            }
            Gpu::Pi(file, before) => {
                let Some(now) = fs::read_to_string(file).ok().and_then(|t| busiest(&t)) else { return (None, None) };
                let load = before.replace(now).and_then(|b| (now.0 > b.0).then(|| (now.1.saturating_sub(b.1) * 100 / (now.0 - b.0)).min(100) as i32));
                (load, None) // it is the same chip as the processor
            }
        }
    }
}

/// "34, 61" for each card.
fn nvidia(text: &str) -> (Option<i32>, Option<i32>) {
    let mut parts = text.lines().next().unwrap_or("").split(',').map(|n| n.trim().parse().ok());
    (parts.next().flatten(), parts.next().flatten())
}

/// The time, and for how long the part that draws has worked, both in the same unit. After
/// a line of titles there is one for each part: its name, the time, how many jobs and for how long.
fn busiest(text: &str) -> Option<(u64, u64)> {
    text.lines().find_map(|l| {
        let mut p = l.split_whitespace();
        if p.next()? != "render" { return None }
        let n: Vec<u64> = p.filter_map(|n| n.parse().ok()).collect();
        Some((*n.first()?, *n.get(2)?))
    })
}

#[cfg(test)]
#[test]
fn reads_the_cards() {
    assert_eq!((nvidia("34, 61\n2, 40\n"), nvidia("[N/A], 61"), nvidia("")), ((Some(34), Some(61)), (None, Some(61)), (None, None)));
    assert_eq!(busiest("queue\ttimestamp\tjobs\truntime\nbin\t2000\t5\t10\nrender\t2000\t7\t900\n"), Some((2000, 900)));
    assert_eq!(busiest("something else"), None);
}
