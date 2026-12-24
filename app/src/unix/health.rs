//! How the PC is doing, as Linux and macOS tell it.
use crate::{health::Health, os::health::Gpu};
use sysinfo::{Components, System};

#[derive(Default)]
pub struct Meter { open: Option<(System, Components, Gpu)> }
impl Meter {
    /// None the first time, as it takes two looks to know anything.
    pub fn look(&mut self) -> Option<Health> {
        let first = self.open.is_none();
        if first { self.open = System::new().ok().zip(Components::new_with_refreshed_list().ok()).map(|(all, parts)| (all, parts, Gpu::default())) }
        let (all, parts, gpu) = self.open.as_mut()?;
        all.refresh_cpu_usage();
        all.refresh_memory();
        for p in parts.iter_mut() { p.refresh() }
        let cpu_temp = warmest(parts.iter().filter_map(|p| Some((p.label(), p.temperature()?))));
        let (load, gpu_temp) = gpu.look();
        let whole = all.total_memory().max(1);
        (!first).then(|| Health { cpu: all.global_cpu_usage().round().clamp(0.0, 100.0) as i32, cpu_temp, gpu: load, gpu_temp, memory: (whole.saturating_sub(all.available_memory()) * 100 / whole) as i32, fps: None })
    }
    /// Nobody looks for now.
    pub fn rest(&mut self) { self.open = None }
}

/// The processor's temperature: the one for all of it if there is one, or else the highest.
fn warmest<'a>(all: impl Iterator<Item = (&'a str, f32)>) -> Option<i32> {
    all.filter(|(_, t)| (1.0..150.0).contains(t)).filter_map(|(name, t)| {
        let n = name.to_lowercase();
        let has = |words: &[&str]| words.iter().any(|w| n.contains(w));
        if has(&["package", "tctl", "tdie", "cpu_thermal", "cpu-thermal", "x86_pkg_temp", "soc_thermal"]) { Some((true, t)) }
        else if has(&["coretemp", "k10temp", "zenpower", "cpu", "pacc", "eacc"]) { Some((false, t)) }
        else { None }
    }).max_by(|a, b| a.partial_cmp(b).unwrap()).map(|t| t.1.round() as i32)
}

/// There is no way to count the frames of any game here. Minecraft tells it through its mod.
pub struct Frames { pub game: u32 }
impl Frames {
    pub fn start(_game: u32) -> Result<Frames, u32> { Err(0) }
    pub fn look(&mut self) -> Option<i32> { None }
}
pub fn stop() {}
pub fn allow() -> bool { false }

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finds_the_processors_temperature() {
        let of = |all: &[(&str, f32)]| warmest(all.iter().copied());
        assert_eq!(of(&[("coretemp Core 0", 71.0), ("coretemp Package id 0", 64.6), ("amdgpu edge", 90.0), ("nvme Composite", 40.0)]), Some(65));
        assert_eq!(of(&[("cpu_thermal temp1", 51.2)]), Some(51), "a Raspberry Pi");
        assert_eq!(of(&[("pACC MTR Temp Sensor1", 51.0), ("eACC MTR Temp Sensor0", 47.0), ("gas gauge battery", 80.0)]), Some(51));
        assert_eq!(of(&[("k10temp Tctl", 0.0), ("acpitz temp1", 20.0)]), None);
    }

    #[test]
    fn looks_at_this_pc() {
        let mut m = Meter::default();
        assert_eq!(m.look(), None);
        std::thread::sleep(std::time::Duration::from_millis(300));
        let h = m.look().unwrap();
        assert!((0..=100).contains(&h.cpu) && (1..=100).contains(&h.memory) && h.gpu.is_none_or(|n| (0..=100).contains(&n)));
        println!("{h:?}");
    }
}
