//! How the PC is doing: processor, graphics card, memory, and frames per second in a
//! game. It only looks while somebody can see it, and keeps nothing.
use crate::{windows::wide, App};
use serde::Serialize;
use serde_json::Value;
use std::{collections::HashMap, io::{Read, Write}, net::TcpStream, ptr::{null, null_mut}, sync::{atomic::{AtomicU32, Ordering::Relaxed}, Mutex}, thread::{self, JoinHandle}, time::{Duration, Instant}};
use windows_sys::{core::GUID, Wdk::Graphics::Direct3D::*, Win32::{Foundation::{FILETIME, LUID}, System::{Diagnostics::Etw::*, Performance::*, SystemInformation::*, Threading::GetSystemTimes}}};

/// Percent and degrees Celsius. None is for what this PC does not tell.
#[derive(Clone, Copy, Default, PartialEq, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Health { pub cpu: i32, pub cpu_temp: Option<i32>, pub gpu: Option<i32>, pub gpu_temp: Option<i32>, pub memory: i32, pub fps: Option<i32> }

/// What is asked for, and what came out.
#[derive(Default)]
pub struct Watch {
    pub now: Option<Health>,
    /// Until when somebody looks at it, and the game to count frames of.
    until: f64,
    game: Option<u32>,
    /// Windows does not let this account count frames.
    pub barred: bool,
}
impl Watch {
    pub fn want(&mut self, now: f64) { self.until = now + 3.0 }
    pub fn play(&mut self, game: Option<u32>) { self.game = game }
}

pub fn run(app: &App) {
    stop(); // it goes on without Grodd, after a crash
    let (mut cpu, mut gpu, mut warmth, mut frames) = (Cpu::default(), None::<Gpu>, Warmth::default(), None::<Frames>);
    loop {
        let (wanted, game) = { let h = app.health.lock().unwrap(); (app.now() < h.until, h.game) };
        if !wanted {
            (gpu, frames) = (None, None);
            cpu = Cpu::default();
            app.health.lock().unwrap().now = None;
            thread::sleep(Duration::from_millis(300));
            continue;
        }
        let first = cpu.before.is_none();
        let card = gpu.get_or_insert_with(Gpu::open);
        match game {
            None => frames = None,
            Some(id) if frames.as_ref().is_none_or(|f| f.game != id) => {
                drop(frames.take()); // the last one has to stop first
                let started = Frames::start(id);
                app.health.lock().unwrap().barred = matches!(started, Err(5)); // access denied
                frames = started.ok();
            }
            _ => {}
        }
        let busy = cpu.look();
        if first { // it takes two looks to know anything
            card.look();
            thread::sleep(Duration::from_millis(250));
            continue;
        }
        let (load, temp) = card.look();
        let now = Health { cpu: busy, cpu_temp: warmth.look(), gpu: load, gpu_temp: temp, memory: memory(), fps: frames.as_mut().and_then(Frames::look) };
        app.health.lock().unwrap().now = Some(now);
        app.wake();
        thread::sleep(Duration::from_millis(1000));
    }
}

// --------------------------------------------------------- processor and memory
#[derive(Default)]
struct Cpu { before: Option<(u64, u64)> }
impl Cpu {
    fn look(&mut self) -> i32 {
        let whole = |t: FILETIME| (t.dwHighDateTime as u64) << 32 | t.dwLowDateTime as u64;
        let (mut idle, mut kernel, mut user) = Default::default();
        unsafe { GetSystemTimes(&mut idle, &mut kernel, &mut user); }
        let now = (whole(idle), whole(kernel) + whole(user)); // the kernel's time includes doing nothing
        let (idle, all) = self.before.replace(now).map_or((0, 0), |b| (now.0.saturating_sub(b.0), now.1.saturating_sub(b.1)));
        if all == 0 { 0 } else { (100 - (idle * 100 / all).min(100)) as i32 }
    }
}

fn memory() -> i32 {
    let mut m = MEMORYSTATUSEX { dwLength: size_of::<MEMORYSTATUSEX>() as u32, ..Default::default() };
    unsafe { GlobalMemoryStatusEx(&mut m); }
    m.dwMemoryLoad as i32
}

/// Windows does not tell how warm the processor is, and reading it takes a driver. Libre
/// Hardware Monitor has one, and tells other programs on this PC if you let it.
#[derive(Default)]
struct Warmth { asked: Option<Instant>, there: bool }
impl Warmth {
    fn look(&mut self) -> Option<i32> {
        if !self.there && self.asked.is_some_and(|at| at.elapsed() < Duration::from_secs(20)) { return None }
        self.asked = Some(Instant::now());
        let temp = Self::ask().and_then(|text| warmest(&serde_json::from_str(&text).ok()?));
        self.there = temp.is_some();
        temp
    }
    fn ask() -> Option<String> {
        let mut to = TcpStream::connect_timeout(&([127, 0, 0, 1], 8085).into(), Duration::from_millis(200)).ok()?;
        to.set_read_timeout(Some(Duration::from_millis(500))).ok()?;
        to.write_all(b"GET /data.json HTTP/1.0\r\nHost: localhost\r\n\r\n").ok()?;
        let mut out = Vec::new();
        to.take(4_000_000).read_to_end(&mut out).ok()?;
        let text = String::from_utf8_lossy(&out);
        let (start, end) = (text.find('{')?, text.rfind('}')?);
        text.get(start..=end).map(String::from)
    }
}

/// The processor's temperature in what Libre Hardware Monitor tells: the one for all of it
/// if there is one, or else the highest.
fn warmest(tree: &Value) -> Option<i32> {
    fn walk(node: &Value, cpu: bool, out: &mut Vec<(bool, f64)>) {
        let text = |key: &str| node[key].as_str().unwrap_or("");
        let cpu = cpu || text("ImageURL").contains("cpu") || ["/amdcpu/", "/intelcpu/"].iter().any(|id| text("SensorId").contains(id));
        if let Some(n) = text("Value").strip_suffix("°C").filter(|_| cpu) {
            let whole = ["Package", "Tctl", "Tdie"].iter().any(|n| text("Text").contains(n));
            let far = text("Text").contains("Distance"); // how far it is from too hot
            if let Some(n) = n.trim().replace(',', ".").parse().ok().filter(|n| !far && *n > 0.0) { out.push((whole, n)) }
        }
        for child in node["Children"].as_array().into_iter().flatten() { walk(child, cpu, out) }
    }
    let mut all = Vec::new();
    walk(tree, false, &mut all);
    all.into_iter().max_by(|a, b| a.partial_cmp(b).unwrap()).map(|t| t.1.round() as i32)
}

// --------------------------------------------------------------- graphics card
/// The one with the most memory of its own, if there are more.
struct Gpu { card: Option<(u32, LUID)>, query: PDH_HQUERY, counter: PDH_HCOUNTER }
impl Gpu {
    fn open() -> Gpu {
        unsafe {
            let mut list: [D3DKMT_ADAPTERINFO; 16] = std::mem::zeroed();
            let mut all = D3DKMT_ENUMADAPTERS2 { NumAdapters: 16, pAdapters: list.as_mut_ptr() };
            let count = if D3DKMTEnumAdapters2(&mut all) == 0 { all.NumAdapters as usize } else { 0 };
            let own = |a: &D3DKMT_ADAPTERINFO| ask::<D3DKMT_SEGMENTSIZEINFO>(a.hAdapter, KMTQAITYPE_GETSEGMENTSIZE).map_or(0, |s| s.DedicatedVideoMemorySize);
            let best = list[..count].iter().max_by_key(|a| own(a)).filter(|a| own(a) > 0).map(|a| (a.hAdapter, a.AdapterLuid));
            for a in &list[..count] { if best.is_none_or(|b| b.0 != a.hAdapter) { D3DKMTCloseAdapter(&D3DKMT_CLOSEADAPTER { hAdapter: a.hAdapter }); } }
            let (mut query, mut counter) = (null_mut(), null_mut());
            if PdhOpenQueryW(null(), 0, &mut query) == 0 {
                PdhAddEnglishCounterW(query, wide(r"\GPU Engine(*)\Utilization Percentage").as_ptr(), 0, &mut counter);
            }
            Gpu { card: best, query, counter }
        }
    }

    /// How busy it is, and how warm.
    fn look(&mut self) -> (Option<i32>, Option<i32>) {
        let Some((card, id)) = self.card else { return (None, None) };
        let temp = unsafe { ask::<D3DKMT_ADAPTER_PERFDATA>(card, KMTQAITYPE_ADAPTERPERFDATA) }.map(|p| (p.Temperature as f64 / 10.0).round() as i32).filter(|t| (1..150).contains(t));
        let name = format!("luid_0x{:08X}_0x{:08X}_", id.HighPart, id.LowPart).to_lowercase();
        (busiest(&self.engines(), &name), temp)
    }

    fn engines(&self) -> Vec<(String, f64)> {
        unsafe {
            if self.query.is_null() || PdhCollectQueryData(self.query) != 0 { return Vec::new() }
            let (mut size, mut count) = (0, 0);
            PdhGetFormattedCounterArrayW(self.counter, PDH_FMT_DOUBLE, &mut size, &mut count, null_mut());
            let mut data = vec![0u64; size as usize / 8 + 1];
            let list = data.as_mut_ptr().cast::<PDH_FMT_COUNTERVALUE_ITEM_W>();
            if size == 0 || PdhGetFormattedCounterArrayW(self.counter, PDH_FMT_DOUBLE, &mut size, &mut count, list) != 0 { return Vec::new() }
            std::slice::from_raw_parts(list, count as usize).iter().map(|i| {
                let len = (0..).take_while(|n| *i.szName.add(*n) != 0).count();
                (String::from_utf16_lossy(std::slice::from_raw_parts(i.szName, len)).to_lowercase(), i.FmtValue.Anonymous.doubleValue)
            }).collect()
        }
    }
}
impl Drop for Gpu {
    fn drop(&mut self) {
        unsafe {
            if let Some((card, _)) = self.card { D3DKMTCloseAdapter(&D3DKMT_CLOSEADAPTER { hAdapter: card }); }
            if !self.query.is_null() { PdhCloseQuery(self.query); }
        }
    }
}

unsafe fn ask<T>(card: u32, what: KMTQUERYADAPTERINFOTYPE) -> Option<T> {
    let mut out: T = std::mem::zeroed();
    let mut q = D3DKMT_QUERYADAPTERINFO { hAdapter: card, Type: what, pPrivateDriverData: (&raw mut out).cast(), PrivateDriverDataSize: size_of::<T>() as u32 };
    (D3DKMTQueryAdapterInfo(&mut q) == 0).then_some(out)
}

/// A card has parts for different work. Like Task Manager, this goes by the busiest one,
/// and adds up what every program does there.
fn busiest(engines: &[(String, f64)], card: &str) -> Option<i32> {
    let mut parts: HashMap<&str, f64> = HashMap::new();
    for (name, load) in engines {
        let Some((_, part)) = name.split_once(card) else { continue };
        *parts.entry(part.split("_engtype").next().unwrap_or(part)).or_default() += load;
    }
    parts.into_values().reduce(f64::max).map(|n| n.round().clamp(0.0, 100.0) as i32)
}

// ----------------------------------------------------------- frames per second
/// Counts the pictures that a game gives to Windows, from what Windows itself writes down
/// about them. Nothing goes into the game, so it cannot tell, and neither can an anti-cheat.
struct Frames { game: u32, session: CONTROLTRACE_HANDLE, reader: Option<JoinHandle<()>>, last: Option<i32>, silent: u8 }

const DXGI: GUID = GUID::from_u128(0xCA11C036_0102_4A2D_A6AD_F03CFED5D3C9);
const D3D9: GUID = GUID::from_u128(0x783ACA0A_790E_4D7F_8451_AA850511C6B9);
const KERNEL: GUID = GUID::from_u128(0x802EC45A_1E99_4B83_9920_87C98277BA9D);
const SESSION: &str = "Grodd";
static GAME: AtomicU32 = AtomicU32::new(0);
/// The pictures by what tells and which window, as a game can have more than one: how many,
/// and when the first and the last were, in units of 100 ns.
#[derive(Clone, Copy)]
struct Shown { kernel: bool, window: u64, count: u32, first: i64, last: i64 }
static COUNT: Mutex<Vec<Shown>> = Mutex::new(Vec::new());

unsafe extern "system" fn one(record: *mut EVENT_RECORD) {
    let r = &*record;
    if r.EventHeader.ProcessId != GAME.load(Relaxed) { return }
    let kernel = r.EventHeader.ProviderId.data1 == KERNEL.data1;
    let window = if kernel || r.UserDataLength < 8 || r.UserData.is_null() { 0 } else { r.UserData.cast::<u64>().read_unaligned() };
    let mut all = COUNT.lock().unwrap();
    let at = r.EventHeader.TimeStamp;
    if let Some(c) = all.iter_mut().find(|c| (c.kernel, c.window) == (kernel, window)) { (c.count, c.last) = (c.count + 1, at) }
    else if all.len() < 64 { all.push(Shown { kernel, window, count: 1, first: at, last: at }) }
}

/// The way Windows wants it: with room for the name after it.
struct Properties(Vec<u64>);
impl Properties {
    fn new() -> Properties {
        let size = size_of::<EVENT_TRACE_PROPERTIES>() + 256;
        let mut p = Properties(vec![0; size / 8 + 1]);
        let e = unsafe { &mut *p.get() };
        e.Wnode.BufferSize = size as u32;
        e.Wnode.Flags = WNODE_FLAG_TRACED_GUID;
        e.Wnode.ClientContext = 1;
        e.LogFileMode = EVENT_TRACE_REAL_TIME_MODE;
        e.LoggerNameOffset = size_of::<EVENT_TRACE_PROPERTIES>() as u32;
        e.BufferSize = 16;
        e.FlushTimer = 1;
        p
    }
    fn get(&mut self) -> *mut EVENT_TRACE_PROPERTIES { self.0.as_mut_ptr().cast() }
}

impl Frames {
    fn start(game: u32) -> Result<Frames, u32> {
        GAME.store(game, Relaxed);
        COUNT.lock().unwrap().clear();
        let name = wide(SESSION);
        let mut session = Default::default();
        unsafe {
            let mut started = StartTraceW(&mut session, name.as_ptr(), Properties::new().get());
            if started == 183 { // already there
                stop();
                started = StartTraceW(&mut session, name.as_ptr(), Properties::new().get());
            }
            if started != 0 { return Err(started) }
            for (who, keyword, events) in [(DXGI, 0, &[42u16, 55][..]), (D3D9, 0, &[1]), (KERNEL, 0x8000000, &[184])] {
                // Only these events: whether to leave them in, nothing, how many, and which.
                let mut only = vec![1u8, 0, events.len() as u8, 0];
                only.extend(events.iter().flat_map(|e| e.to_le_bytes()));
                let mut filter = EVENT_FILTER_DESCRIPTOR { Ptr: only.as_ptr() as u64, Size: only.len() as u32, Type: EVENT_FILTER_TYPE_EVENT_ID };
                let how = ENABLE_TRACE_PARAMETERS { Version: 2, EnableFilterDesc: &mut filter, FilterDescCount: 1, ..std::mem::zeroed() };
                EnableTraceEx2(session, &who, EVENT_CONTROL_CODE_ENABLE_PROVIDER, 4, keyword, 0, 0, &how);
            }
        }
        let reader = thread::spawn(move || unsafe {
            let mut name = wide(SESSION);
            let mut log: EVENT_TRACE_LOGFILEW = std::mem::zeroed();
            log.LoggerName = name.as_mut_ptr();
            log.Anonymous1.ProcessTraceMode = PROCESS_TRACE_MODE_REAL_TIME | PROCESS_TRACE_MODE_EVENT_RECORD;
            log.Anonymous2.EventRecordCallback = Some(one);
            let trace = OpenTraceW(&mut log);
            if trace.Value == u64::MAX { return }
            ProcessTrace(&trace, 1, null(), null()); // until the session stops
            CloseTrace(trace);
        });
        Ok(Frames { game, session, reader: Some(reader), last: None, silent: 0 })
    }

    /// Since the last look. Windows tells about the pictures in batches, so now and then there
    /// are none for a moment.
    fn look(&mut self) -> Option<i32> {
        match fps(&std::mem::take(&mut *COUNT.lock().unwrap())) {
            None if self.silent < 3 => self.silent += 1,
            now => (self.last, self.silent) = (now, 0),
        }
        self.last
    }
}
impl Drop for Frames {
    fn drop(&mut self) {
        unsafe { ControlTraceW(self.session, null(), Properties::new().get(), EVENT_TRACE_CONTROL_STOP); }
        if let Some(r) = self.reader.take() { let _ = r.join(); }
    }
}

/// Windows keeps counting until it is told not to, also when Grodd is gone.
pub fn stop() {
    unsafe { ControlTraceW(Default::default(), wide(SESSION).as_ptr(), Properties::new().get(), EVENT_TRACE_CONTROL_STOP); }
}

/// The busiest window. What the kernel says is only for games that do not use DirectX.
fn fps(all: &[Shown]) -> Option<i32> {
    let most = |kernel| all.iter().filter(|c| c.kernel == kernel && c.last > c.first).max_by_key(|c| c.count);
    most(false).or(most(true)).map(|c| ((c.count - 1) as f64 * 1e7 / (c.last - c.first) as f64).round() as i32)
}

/// Lets this account count frames, by putting it in the group Windows has for that. It
/// asks for an administrator, and works after signing in again.
pub fn allow() -> bool {
    let user = |key: &str| std::env::var(key).unwrap_or_default().replace('\'', "''");
    let command = format!("-NoProfile -WindowStyle Hidden -Command \"Add-LocalGroupMember -SID S-1-5-32-559 -Member '{}\\{}'\"", user("USERDOMAIN"), user("USERNAME"));
    let shell = std::env::var("SystemRoot").unwrap_or(r"C:\Windows".into()) + r"\System32\WindowsPowerShell\v1.0\powershell.exe";
    crate::windows::as_administrator(&shell, &command)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finds_the_processors_temperature() {
        let tree = |cpu: &str| serde_json::from_str::<Value>(&format!(r#"{{"Text":"Sensor","Children":[{{"Text":"PC","Children":[
            {{"Text":"A card","ImageURL":"images_icon/nvidia.png","Children":[{{"Text":"Temperatures","Children":[{{"Text":"GPU Core","Value":"91,0 °C","Children":[]}}]}}]}},
            {{"Text":"A processor","ImageURL":"images_icon/cpu.png","Children":[{{"Text":"Powers","Children":[{{"Text":"CPU Package","Value":"99.0 W"}}]}},{{"Text":"Temperatures","Children":[{cpu}]}}]}}]}}]}}"#)).unwrap();
        assert_eq!(warmest(&tree(r#"{"Text":"CPU Core #1","Value":"71.0 °C"},{"Text":"CPU Package","Value":"64,6 °C"},{"Text":"CPU Core #1 Distance to TjMax","Value":"88 °C"}"#)), Some(65));
        assert_eq!(warmest(&tree(r#"{"Text":"Core #1","Value":"51.0 °C"},{"Text":"Core #2","Value":"57.2 °C"},{"Text":"Bad","Value":"-"}"#)), Some(57));
        assert_eq!((warmest(&tree("")), warmest(&Value::Null)), (None, None));
    }

    #[test]
    fn the_busiest_part_of_a_card() {
        let e = |pid, card, eng, load| (format!("pid_{pid}_luid_0x00000000_0x0000{card}_phys_0_eng_{eng}_engtype_3d"), load);
        let all = [e(1, "abcd", 0, 40.0), e(2, "abcd", 0, 21.4), e(1, "abcd", 3, 50.0), e(1, "ffff", 0, 99.0)];
        assert_eq!(busiest(&all, "luid_0x00000000_0x0000abcd_"), Some(61));
        assert_eq!(busiest(&all, "luid_0x00000000_0x00001234_"), None);
        assert_eq!(busiest(&[e(1, "abcd", 0, 180.0)], "luid_0x00000000_0x0000abcd_"), Some(100));
    }

    #[test]
    fn counts_frames() {
        let shown = |kernel, window, count, seconds: f64| Shown { kernel, window, count, first: 5, last: 5 + (seconds * 1e7) as i64 };
        assert_eq!((fps(&[]), fps(&[shown(false, 1, 1, 0.0)])), (None, None));
        assert_eq!(fps(&[shown(false, 1, 121, 1.0), shown(false, 2, 31, 1.0), shown(true, 0, 401, 1.0)]), Some(120), "the game's own window");
        assert_eq!(fps(&[shown(true, 0, 31, 0.5)]), Some(60), "Vulkan and OpenGL");
    }

    #[test]
    fn looks_at_this_pc() {
        let (mut c, mut g) = (Cpu::default(), Gpu::open());
        (c.look(), g.look());
        thread::sleep(Duration::from_millis(300));
        let (load, temp) = g.look();
        assert!((0..=100).contains(&c.look()) && (1..=100).contains(&memory()));
        assert!(load.is_none_or(|n| (0..=100).contains(&n)) && temp.is_none_or(|n| (1..150).contains(&n)));
        println!("graphics card {load:?}% {temp:?} degrees, memory {}%", memory());
    }
}
