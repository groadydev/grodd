//! Hears music, so the companion can nod along. It only listens to what the music
//! app itself plays, only while it plays, and keeps nothing but the beats. It never
//! uses the microphone.
use crate::{browser, cover, settings::plain, Button, beat::{Beat, Tracker, RATE}, settings::Settings, songs::{fingerprint, Guide}, watch, windows::program_of, App};
use std::{mem::{size_of, ManuallyDrop}, sync::{atomic::Ordering::Relaxed, mpsc, Arc, Mutex}, thread::sleep, time::{Duration, Instant}};
use windows_core::{implement, Interface, Ref, Result};
use windows::Win32::Media::Audio::{Endpoints::IAudioMeterInformation, *};
use windows::Win32::System::Com::{StructuredStorage::PROPVARIANT, *};
use windows::Win32::System::{SystemInformation::GetSystemTimePreciseAsFileTime, Variant::VT_BLOB};
use windows::Media::Control::*;

/// Quieter than this is silence.
const SILENT: f32 = 1e-5;
/// Gaps between songs shorter than this do not count as stopping.
const GAP: Duration = Duration::from_secs(4);

/// What is playing, and when there is a beat, in seconds like App::now.
#[derive(Clone, Default, PartialEq, Debug)]
pub struct Music { pub name: String, pub title: Option<String>, pub beat: Option<(f64, f64)>, /** Heard, or only remembered. */ pub heard: bool, pub dress: String, pub song: Option<Song> }

/// The song itself, in letters the display has. Lengths are in seconds, 0 for unknown.
#[derive(Clone, Default, PartialEq, Debug)]
pub struct Song { pub title: String, pub artist: String, /** When it would have started, like App::now. */ pub began: f64, pub length: f64, pub cover: Option<scene::Cover> }

struct Player { exe: String, process: u32, loud: bool, device: IMMDevice }

/// Every program that has sound open, on any speaker or headphones.
fn players() -> Result<Vec<Player>> {
    let mut out = Vec::new();
    unsafe {
        let all: IMMDeviceEnumerator = CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL)?;
        let devices = all.EnumAudioEndpoints(eRender, DEVICE_STATE_ACTIVE)?;
        for d in 0..devices.GetCount()? {
            let device = devices.Item(d)?;
            let Ok(sessions) = device.Activate::<IAudioSessionManager2>(CLSCTX_ALL, None).and_then(|m| m.GetSessionEnumerator()) else { continue };
            for i in 0..sessions.GetCount()? {
                let Ok(control) = sessions.GetSession(i).and_then(|s| s.cast::<IAudioSessionControl2>()) else { continue };
                let Ok(process) = control.GetProcessId() else { continue };
                let Some((_, exe)) = program_of(process) else { continue };
                let loud = control.GetState() == Ok(AudioSessionStateActive)
                    && control.cast::<IAudioMeterInformation>().and_then(|m| m.GetPeakValue()).is_ok_and(|p| p > SILENT);
                out.push(Player { exe, process, loud, device: device.clone() });
            }
        }
    }
    Ok(out)
}

/// The other programs that have sound open, for the window. Those making sound come first.
pub fn programs() -> Vec<(String, bool)> {
    std::thread::spawn(|| {
        unsafe { let _ = CoInitializeEx(None, COINIT_MULTITHREADED); }
        let mut out: Vec<(String, bool)> = players().unwrap_or_default().into_iter().filter(|p| p.process != std::process::id()).map(|p| (p.exe, p.loud)).collect();
        out.sort_by_key(|(exe, loud)| (exe.to_lowercase(), !loud));
        out.dedup_by_key(|(exe, _)| exe.to_lowercase());
        out.sort_by_key(|(_, loud)| !loud);
        out
    }).join().unwrap_or_default()
}

#[implement(IActivateAudioInterfaceCompletionHandler)]
struct Ready(mpsc::Sender<()>);
impl IActivateAudioInterfaceCompletionHandler_Impl for Ready_Impl {
    fn ActivateCompleted(&self, _: Ref<IActivateAudioInterfaceAsyncOperation>) -> Result<()> {
        let _ = self.0.send(());
        Ok(())
    }
}

/// A recording of what one program plays. Before Windows 11 that does not exist, so
/// there it is what the speakers play.
struct Ear { client: IAudioClient, capture: IAudioCaptureClient }

impl Ear {
    fn open(player: &Player) -> Result<Ear> {
        Self::one_program(player.process).and_then(Self::start)
            .or_else(|_| Self::start(unsafe { player.device.Activate(CLSCTX_ALL, None)? }))
    }

    fn one_program(process: u32) -> Result<IAudioClient> {
        let mut what = AUDIOCLIENT_ACTIVATION_PARAMS {
            ActivationType: AUDIOCLIENT_ACTIVATION_TYPE_PROCESS_LOOPBACK,
            Anonymous: AUDIOCLIENT_ACTIVATION_PARAMS_0 {
                ProcessLoopbackParams: AUDIOCLIENT_PROCESS_LOOPBACK_PARAMS { TargetProcessId: process, ProcessLoopbackMode: PROCESS_LOOPBACK_MODE_INCLUDE_TARGET_PROCESS_TREE },
            },
        };
        // It points at `what`, which is not Windows's to free, so it is never dropped.
        let mut wrapped = ManuallyDrop::new(PROPVARIANT::default());
        let (tell, done) = mpsc::channel();
        unsafe {
            let inside = &mut *wrapped.Anonymous.Anonymous;
            inside.vt = VT_BLOB;
            inside.Anonymous.blob = BLOB { cbSize: size_of::<AUDIOCLIENT_ACTIVATION_PARAMS>() as u32, pBlobData: &mut what as *mut _ as *mut u8 };
            let ready: IActivateAudioInterfaceCompletionHandler = Ready(tell).into();
            let asked = ActivateAudioInterfaceAsync(VIRTUAL_AUDIO_DEVICE_PROCESS_LOOPBACK, &IAudioClient::IID, Some(&*wrapped), &ready)?;
            let _ = done.recv_timeout(Duration::from_secs(5));
            let (mut result, mut client) = (Default::default(), None);
            asked.GetActivateResult(&mut result, &mut client)?;
            result.ok()?;
            client.ok_or(windows_core::Error::empty())?.cast()
        }
    }

    fn start(client: IAudioClient) -> Result<Ear> {
        let format = WAVEFORMATEX { wFormatTag: 3 /* numbers from -1 to 1 */, nChannels: 2, nSamplesPerSec: RATE, nAvgBytesPerSec: RATE * 8, nBlockAlign: 8, wBitsPerSample: 32, cbSize: 0 };
        unsafe {
            let how = AUDCLNT_STREAMFLAGS_LOOPBACK | AUDCLNT_STREAMFLAGS_AUTOCONVERTPCM | AUDCLNT_STREAMFLAGS_SRC_DEFAULT_QUALITY;
            client.Initialize(AUDCLNT_SHAREMODE_SHARED, how, 2_000_000, 0, &format, None)?;
            let capture = client.GetService()?;
            client.Start()?;
            Ok(Ear { client, capture })
        }
    }

    /// Hands over what was played since the last time.
    fn hear(&self, to: &mut Tracker) -> Result<()> {
        unsafe {
            while self.capture.GetNextPacketSize()? > 0 {
                let (mut data, mut frames, mut flags) = (std::ptr::null_mut(), 0, 0);
                self.capture.GetBuffer(&mut data, &mut frames, &mut flags, None, None)?;
                if flags & AUDCLNT_BUFFERFLAGS_SILENT.0 as u32 != 0 || data.is_null() {
                    to.feed(std::iter::repeat_n(0.0, frames as usize));
                } else {
                    to.feed(std::slice::from_raw_parts(data as *const [f32; 2], frames as usize).iter().map(|[l, r]| (l + r) / 2.0));
                }
                self.capture.ReleaseBuffer(frames)?;
            }
        }
        Ok(())
    }
}
impl Drop for Ear {
    fn drop(&mut self) { unsafe { let _ = self.client.Stop(); } }
}

fn find(s: &Settings) -> Option<(Player, String)> {
    // Lets a test play its own music next to yours.
    let only = if cfg!(debug_assertions) { std::env::var("COMPANION_ONLY").ok() } else { None };
    let mut loud = players().ok()?.into_iter().filter(|p| p.loud && only.as_ref().is_none_or(|o| p.exe.eq_ignore_ascii_case(o))).collect::<Vec<_>>();
    let known = loud.iter().enumerate().find_map(|(i, p)| Some((i, watch::music_app(s, &p.exe)?)));
    // A browser only counts while it plays a song. One you added yourself always does.
    let (i, name) = known.or_else(|| loud.iter().enumerate().find_map(|(i, p)| {
        let name = browser::name(&p.exe).filter(|_| s.on("music.browser"))?;
        playing(&p.exe, true).ok()??;
        Some((i, name.into()))
    }))?;
    Some((loud.swap_remove(i), name))
}

/// Follows the music for as long as the app runs.
pub fn run(app: Arc<App>) {
    unsafe { let _ = CoInitializeEx(None, COINIT_MULTITHREADED); }
    // Not needed during a game, which goes before music, unless the player is on the screen.
    let wanted = || {
        let (s, state) = (app.settings(), app.state.lock().unwrap());
        (s.on("follow") && s.on("music.on") && (!state.playing || state.scene == "player")).then_some(s)
    };
    loop {
        if let Some((player, name)) = wanted().and_then(|s| find(&s)) {
            let _ = follow(&app, &player, name, &wanted);
            app.hear(None);
        }
        sleep(Duration::from_millis(1500));
    }
}

/// What a music app tells Windows about its song, for the buttons on a keyboard.
#[derive(Clone, PartialEq, Debug)]
struct Now { key: String, title: String, dress: String, /** When it would have started, by our clock. */ began: f64 }

/// Who to look like for this music: everyone on the song who has a face, as in
/// "kanye+jay". The names are those in design/companion.js.
pub fn dress(artist: &str, title: &str, album: &str) -> String {
    const FACES: [(&str, &str); 41] = [
        ("kanye west", "kanye"), ("kanye", "kanye"), ("ye", "ye"), ("jay-z", "jay"), ("jay z", "jay"), ("jaÿ-z", "jay"), ("ty dolla $ign", "ty"), ("ty dolla sign", "ty"),
        ("drake", "drake"), ("kid cudi", "cudi"), ("childish gambino", "gambino"), ("donald glover", "gambino"), ("frank ocean", "ocean"), ("big sean", "sean"),
        ("2 chainz", "chainz"), ("2chainz", "chainz"), ("pusha t", "pusha"), ("pusha-t", "pusha"), ("clipse", "pusha"), ("rick ross", "ross"), ("future", "future"), ("chief keef", "keef"),
        ("king von", "von"), ("eminem", "eminem"), ("slim shady", "eminem"), ("travis scott", "travis"), ("travi$ scott", "travis"), ("lil wayne", "wayne"), ("tyler the creator", "tyler"), ("michael jackson", "michael"), ("the jackson 5", "thriller"), ("jackson 5", "thriller"), ("the jacksons", "thriller"),
        ("håkan hellström", "hakan"), ("hakan hellstrom", "hakan"), ("veronica maggio", "veronica"), ("kendrick lamar", "kendrick"), ("kendrick", "kendrick"),
        ("j. cole", "cole"), ("j cole", "cole"), ("j.cole", "cole"),
    ];
    // Others who changed over the years: on their own albums, and on songs of theirs.
    const ERAS: [(&str, &str); 23] = [
        ("so far gone", "takecare"), ("thank me later", "takecare"), ("take care", "takecare"), ("room for improvement", "takecare"), ("comeback season", "takecare"),
        ("nothing was the same", "nothing"), ("reading this it's too late", "views"), ("what a time to be alive", "views"), ("views", "views"), ("more life", "views"), ("scorpion", "views"), ("care package", "nothing"),
        ("honestly, nevermind", "dogs"), ("her loss", "dogs"), ("for all the dogs", "dogs"),
        ("$ome $exy $ongs", "iceman"), ("some sexy songs", "iceman"), ("iceman", "iceman"), ("habibti", "iceman"), ("maid of honour", "iceman"), ("maid of honor", "iceman"),
        ("mr. morale", "morale"), ("mr morale", "morale"),
    ];
    const ERA_SONGS: [(&str, &str); 55] = [
        ("best i ever had", "takecare"), ("successful", "takecare"), ("forever", "takecare"), ("over", "takecare"), ("find your love", "takecare"), ("miss me", "takecare"), ("fancy", "takecare"),
        ("headlines", "takecare"), ("marvins room", "takecare"), ("marvin's room", "takecare"), ("the motto", "takecare"), ("hyfr", "takecare"), ("make me proud", "takecare"), ("crew love", "takecare"), ("take care", "takecare"),
        ("started from the bottom", "nothing"), ("hold on, we're going home", "nothing"), ("worst behavior", "nothing"), ("pound cake", "nothing"), ("from time", "nothing"), ("too much", "nothing"), ("furthest thing", "nothing"), ("0 to 100", "nothing"),
        ("energy", "views"), ("know yourself", "views"), ("legend", "views"), ("back to back", "views"), ("hotline bling", "views"), ("jumpman", "views"), ("one dance", "views"), ("controlla", "views"), ("too good", "views"), ("pop style", "views"),
        ("fake love", "views"), ("passionfruit", "views"), ("portland", "views"), ("god's plan", "views"), ("nice for what", "views"), ("in my feelings", "views"), ("nonstop", "views"),
        ("massive", "dogs"), ("sticky", "dogs"), ("jimmy cooks", "dogs"), ("rich flex", "dogs"), ("search & rescue", "dogs"), ("slime you out", "dogs"), ("first person shooter", "dogs"), ("idgaf", "dogs"),
        ("nokia", "iceman"), ("gimme a hug", "iceman"), ("what did i miss?", "iceman"), ("which one", "iceman"),
        ("n95", "morale"), ("silent hill", "morale"), ("die hard", "morale"),
    ];
    const ALBUMS: [(&str, &str); 12] = [
        ("college dropout", "dropout"), ("late registration", "late"), ("graduation", "graduation"), ("808s", "heartbreak"),
        ("dark twisted fantasy", "fantasy"), ("watch the throne", "throne"), ("yeezus", "yeezus"), ("life of pablo", "pablo"),
        ("kids see ghosts", "kanye"), ("donda", "donda"), ("vultures", "vultures"), ("bully", "ye"),
    ];
    // Michael Jackson looked different up to Thriller. Collections and web players do not
    // name the album a song was on, so the songs themselves count too.
    const EARLY_ALBUMS: [&str; 7] = ["off the wall", "thriller", "got to be there", "music & me", "music and me", "forever, michael", "farewell my summer love"];
    const EARLY_SONGS: [&str; 28] = [
        "don't stop 'til you get enough", "don't stop til you get enough", "rock with you", "off the wall", "she's out of my life", "girlfriend", "working day and night", "workin' day and night",
        "get on the floor", "i can't help it", "it's the falling in love", "burn this disco out", "startin' somethin'", "starting something", "baby be mine", "the girl is mine", "thriller", "beat it",
        "billie jean", "human nature", "p.y.t.", "pretty young thing", "the lady in my life", "rockin' robin", "got to be there", "ain't no sunshine", "one day in your life", "say say say",
    ];
    // The faces in "One, Two & Three (feat. Four)". Groups are the people in them.
    let faces = |text: &str| {
        let mut text = text.replace("tyler, the creator", "tyler the creator").replace("kids see ghosts", "kanye west, kid cudi").replace("the throne", "kanye west, jay-z").replace("¥$", "ye, ty dolla $ign");
        for between in [" feat. ", "(feat. ", "[feat. ", " feat ", " ft. ", "(ft. ", "[ft. ", " ft ", " featuring ", "(featuring ", "(with ", "[with ", " with ", " x ", " and ", ";", "/", "&", "+", "(", ")", "[", "]"] { text = text.replace(between, ",") }
        text.split(',').filter_map(|n| FACES.iter().find(|f| f.0 == n.trim()).map(|f| f.1)).collect::<Vec<_>>()
    };
    let (artist, title, album) = (artist.to_lowercase(), title.to_lowercase(), album.to_lowercase());
    // In a title only what follows one of these is a name.
    let guests = ["feat. ", "feat ", "ft. ", "ft ", "featuring ", "(with ", "[with "].iter()
        .filter_map(|word| title.match_indices(word).map(|(at, _)| at).find(|&at| at > 0 && (word.starts_with(['(', '[']) || title[..at].ends_with([' ', '(', '['])))
            .map(|at| (at, at + word.len()))).min();
    let mut all = faces(&artist);
    let song = title.replace(['’', '‘'], "'").replace("say, say, say", "say say say");
    let is_ben = |text: &str| text.split(['(', '[', '-']).next().unwrap_or("").trim() == "ben";
    let early = is_ben(&album) || is_ben(&song) || EARLY_ALBUMS.iter().any(|a| album.contains(a)) || EARLY_SONGS.iter().any(|s| song.contains(s));
    let his = |all: &[&'static str]| all.iter().copied().find(|n| ["kanye", "ye"].contains(n));
    let (own, group) = (his(&all), if artist.contains("¥$") { Some("vultures") } else { artist.contains("the throne").then_some("throne") });
    // On his own albums he looks as he did then, and the people he made them with are there too.
    let era = own.and_then(|_| ALBUMS.iter().find(|a| album.contains(a.0)));
    match era.map_or("", |a| a.0) { "watch the throne" => all.push("jay"), "kids see ghosts" => all.push("cudi"), "vultures" => all.push("ty"), _ => {} }
    let plain = song.split(['(', '[', '-', '/']).next().unwrap_or("").trim();
    for name in &mut all {
        let theirs = |e: &&(&str, &'static str)| (if e.1 == "morale" { "kendrick" } else { "drake" }) == *name;
        let now = ERAS.iter().filter(theirs).find(|e| album.replace('’', "'").contains(e.0)).or(ERA_SONGS.iter().filter(theirs).find(|e| plain == e.0));
        if let Some(e) = now { *name = e.1 }
    }
    if let Some((_, end)) = guests { all.extend(faces(&title[end..])) }
    if early { for name in &mut all { if *name == "michael" { *name = "thriller" } } }
    // Kanye always comes first, then everyone in the order they are named.
    let first = era.map(|a| a.1).or(group).or((own.is_some() && album.split(['(', '[']).next().unwrap_or("").trim() == "ye").then_some("kanye")).or(own).or(his(&all));
    let mut out: Vec<&str> = first.into_iter().collect();
    for name in all { if !["kanye", "ye"].contains(&name) && !out.contains(&name) { out.push(name) } }
    out.truncate(12);
    out.join("+")
}

/// The cover of the song that is on. It may come a little after the name, or be the one
/// from the song before at first, so it looks a few times.
#[derive(Default)]
struct Sleeve { song: String, looks: u32, cover: Option<scene::Cover> }
impl Sleeve {
    fn look(&mut self, song: String, get: impl FnOnce() -> Option<scene::Cover>) -> Option<scene::Cover> {
        if self.song != song { *self = Sleeve { song, ..Sleeve::default() } }
        if [0, 1, 3, 7, 15, 40].contains(&self.looks) { self.cover = get().or(self.cover) }
        self.looks = self.looks.saturating_add(1);
        self.cover
    }
}

/// Firefox and its relatives only give a number instead of their name.
fn nameless(id: &str) -> bool { !id.is_empty() && id.bytes().all(|b| b.is_ascii_hexdigit()) }

/// Which one the music buttons are for: the music that is on, or else the one that was.
/// The sessions are what they call themselves, and if they are playing.
fn meant(sessions: &[(String, bool)], last: &str, known: impl Fn(&str) -> bool) -> Option<usize> {
    let last = last.rsplit_once('.').map_or(last, |e| e.0).to_lowercase();
    let named = |id: &str| !last.is_empty() && id.contains(&last);
    let someone = sessions.iter().any(|s| named(&s.0));
    sessions.iter().enumerate().filter_map(|(i, (id, playing))| {
        let ours = named(id) || !last.is_empty() && !someone && nameless(id);
        (ours || known(id)).then_some(((*playing, ours), i))
    }).max_by_key(|(rank, i)| (*rank, std::cmp::Reverse(*i))).map(|(_, i)| i)
}

/// Previous, pause and next, like the buttons on a keyboard. Pause also goes on again.
pub fn control(app: &App, button: Button) {
    let (settings, last) = (app.settings(), app.player.lock().unwrap().clone());
    // An app can take a while to answer, and the screen should not wait for it.
    std::thread::spawn(move || -> Result<()> {
        unsafe { let _ = CoInitializeEx(None, COINIT_MULTITHREADED); }
        let all = GlobalSystemMediaTransportControlsSessionManager::RequestAsync()?.join()?;
        let mut sessions = all.GetSessions()?.into_iter().collect::<Vec<_>>();
        let only = if cfg!(debug_assertions) { std::env::var("COMPANION_ONLY").ok().map(|o| o.trim_end_matches(".exe").to_lowercase()) } else { None };
        if let Some(only) = &only { sessions.retain(|s| s.SourceAppUserModelId().is_ok_and(|id| id.to_string().to_lowercase().contains(only))) }
        let about = |s: &GlobalSystemMediaTransportControlsSession| -> Result<_> {
            Ok((s.SourceAppUserModelId()?.to_string().to_lowercase(), s.GetPlaybackInfo()?.PlaybackStatus()? == GlobalSystemMediaTransportControlsSessionPlaybackStatus::Playing))
        };
        let told = sessions.iter().map(|s| about(s).unwrap_or_default()).collect::<Vec<_>>();
        // Some say "Spotify.exe", those from the store "Something_123!Spotify".
        let known = |id: &str| [id.to_string(), format!("{}.exe", id.rsplit('!').next().unwrap_or(id))].iter().any(|exe| watch::music_app(&settings, exe).is_some());
        let session = match meant(&told, &last, known) {
            Some(i) => sessions[i].clone(),
            None if only.is_some() => return Ok(()),
            None => all.GetCurrentSession()?, // what Windows would pick
        };
        match button {
            Button::Previous => session.TrySkipPreviousAsync()?,
            Button::Pause => session.TryTogglePlayPauseAsync()?,
            Button::Next => session.TrySkipNextAsync()?,
            Button::View => return Ok(()),
        }.join()?;
        Ok(())
    });
}

/// What is needed for the beat, and what to show.
type Told = (Option<Now>, Option<Song>);

/// What a program says that it plays.
struct Playing { about: GlobalSystemMediaTransportControlsSessionMediaProperties, line: GlobalSystemMediaTransportControlsSessionTimelineProperties, title: String, artist: String, album: String, length: f64 }

/// What this program plays now. With `songs`, only when that is a song.
fn playing(exe: &str, songs: bool) -> Result<Option<Playing>> {
    let name = exe.rsplit_once('.').map_or(exe, |e| e.0).to_lowercase();
    let mut all = Vec::new();
    for s in GlobalSystemMediaTransportControlsSessionManager::RequestAsync()?.join()?.GetSessions()? {
        all.push((s.SourceAppUserModelId()?.to_string().to_lowercase(), s));
    }
    // One that gives its name goes before those that do not.
    all.sort_by_key(|(id, _)| !id.contains(&name));
    for (id, s) in all {
        let ours = id.contains(&name) || nameless(&id);
        if !ours || s.GetPlaybackInfo()?.PlaybackStatus()? != GlobalSystemMediaTransportControlsSessionPlaybackStatus::Playing { continue }
        let (about, line) = (s.TryGetMediaPropertiesAsync()?.join()?, s.GetTimelineProperties()?);
        let (length, album) = (line.EndTime()?.Duration as f64 / 1e7, about.AlbumTitle()?.to_string());
        let (mut title, mut artist) = (about.Title()?.to_string(), about.Artist()?.to_string());
        if songs {
            let Some(song) = browser::song(&title, &artist, &album, length) else { continue };
            (title, artist) = song;
        }
        return Ok(Some(Playing { about, line, title, artist, album, length }));
    }
    Ok(None)
}

fn now_playing(app: &App, exe: &str, songs: bool, sleeve: &mut Sleeve) -> Result<Told> {
    if let Some(Playing { about, line, title, artist, album, length }) = playing(exe, songs)? {
        let told = line.LastUpdatedTime()?.UniversalTime;
        if title.trim().is_empty() { return Ok((None, None)) }
        let cover = sleeve.look(format!("{artist}\n{title}\n{length}"), || {
            let by = about.AlbumArtist().map(|a| a.to_string()).unwrap_or_default();
            cover::drawn(&format!("{artist}, {by}"), &album).or_else(|| cover::of(&about).ok())
        });
        let short = |text: &str| plain(text).chars().take(60).collect::<String>().trim().to_string();
        let mut song = Song { title: short(&title), artist: short(&artist), cover, ..Song::default() };
        if song.title.is_empty() { song.title = "Unknown title".into() } // written in letters the display does not have
        if length <= 0.0 || told <= 0 { return Ok((None, Some(song))) }
        // The place it told, plus the time since then.
        let clock = unsafe { GetSystemTimePreciseAsFileTime() };
        let since = ((clock.dwHighDateTime as i64) << 32 | clock.dwLowDateTime as i64) - told;
        let began = app.now() - (line.Position()?.Duration + since) as f64 / 1e7;
        (song.began, song.length) = (began, length);
        let now = fingerprint(&artist, &title, length).map(|key| Now { key, dress: dress(&artist, &title, &album), title: title.clone(), began });
        return Ok((now, Some(song)));
    }
    Ok((None, None))
}

/// Keeps asking on a thread of its own, since the answer can take a while. It stops
/// when nobody holds the other end any more.
fn watch_song(app: &Arc<App>, exe: &str, songs: bool) -> Arc<Mutex<Told>> {
    let out = Arc::new(Mutex::new((None, None)));
    let (app, exe, to) = (app.clone(), exe.to_string(), Arc::downgrade(&out));
    std::thread::spawn(move || {
        unsafe { let _ = CoInitializeEx(None, COINIT_MULTITHREADED); }
        let mut sleeve = Sleeve::default();
        while to.strong_count() > 0 {
            let now = now_playing(&app, &exe, songs, &mut sleeve).unwrap_or_default();
            if let Some(to) = to.upgrade() { *to.lock().unwrap() = now }
            sleep(Duration::from_millis(400));
        }
    });
    out
}

fn follow(app: &Arc<App>, player: &Player, name: String, wanted: &dyn Fn() -> Option<Settings>) -> Result<()> {
    *app.player.lock().unwrap() = player.exe.clone();
    app.hear(Some(Music { name: name.clone(), ..Music::default() }));
    let (mut ear, mut tracker) = (Ear::open(player)?, Tracker::default());
    let (mut last_loud, mut looked, mut thought, mut saved) = (Instant::now(), Instant::now(), Instant::now(), Instant::now());
    // When step 0 was, by our clock. Sound comes in lumps, so the earliest is the truest.
    let mut start = f64::MAX;
    let remember = app.settings().on("music.remember");
    // Then it only counts as music for as long as it is a song.
    let songs = watch::music_app(&app.settings(), &player.exe).is_none();
    let told = watch_song(app, &player.exe, songs);
    let (mut song, mut guide): (Option<Now>, _) = (None, Guide::default());
    app.speed.store(0, Relaxed);
    let done = loop {
        sleep(Duration::from_millis(10));
        ear.hear(&mut tracker)?;
        let began = app.now() - tracker.steps as f64 / 100.0;
        if tracker.steps > 0 {
            if began - start > 0.15 { // some sound went missing, so what came before no longer fits
                (tracker, start) = (Tracker::default(), f64::MAX);
                ear = Ear::open(player)?;
                continue;
            }
            // Creeps along slowly, since two clocks never run exactly alike.
            start = began.min(start + 1e-6);
        }
        if looked.elapsed() > Duration::from_secs(1) {
            looked = Instant::now();
            let Some(s) = wanted() else { break Ok(()) };
            if s.on("music.remember") != remember { break Ok(()) } // starts over with the new choice
            let known = watch::music_app(&s, &player.exe);
            let music = if songs { known.is_none() && s.on("music.browser") && told.lock().unwrap().1.is_some() } else { known.as_ref() == Some(&name) };
            let still = music && players()?.into_iter().any(|p| p.loud && p.process == player.process);
            if still { last_loud = Instant::now() } else if last_loud.elapsed() > GAP { break Ok(()) }
        }
        let faster = app.speed.swap(0, Relaxed);
        let (new, shown) = told.lock().unwrap().clone();
        let other = new.as_ref().map(|n| &n.key) != song.as_ref().map(|n| &n.key);
        if !other && faster == 0 && thought.elapsed() < Duration::from_millis(400) { continue }
        thought = Instant::now();

        let mut songs = app.songs.lock().unwrap();
        if other {
            songs.save();
            guide = Guide::new(&songs, new.as_ref().map(|n| n.key.clone()).filter(|_| remember));
            // What came before belongs to another song, unless this one was only just named.
            if song.is_some() { (tracker, start) = (Tracker::default(), f64::MAX) }
            song = new;
        } else if let (Some(song), Some(new)) = (&mut song, new) {
            let off = new.began - song.began;
            if off.abs() > 0.7 { // somebody skipped to another place
                guide.jumped();
                (tracker, start) = (Tracker::default(), f64::MAX);
                song.began = new.began;
            } else {
                song.began += 0.2 * off;
            }
        }
        if faster != 0 { guide.speed(&mut songs, (faster as f64).exp2()); songs.save(); }
        let heard = tracker.beat().filter(|_| start < f64::MAX).map(|b| (start + b.at / 100.0, b.period / 100.0));
        let beat = guide.next(&mut songs, song.as_ref().map(|s| s.began), heard, app.now());
        // What it remembers is where the listening starts from.
        if let Some((at, every)) = guide.known().filter(|_| heard.is_none() && start < f64::MAX) { tracker.expect(Beat { at: (at - start) * 100.0, period: every * 100.0 }) }
        if saved.elapsed() > Duration::from_secs(20) { saved = Instant::now(); songs.save(); }
        drop(songs);
        app.hear(Some(Music { name: name.clone(), title: song.as_ref().map(|s| s.title.clone()), beat, heard: heard.is_some(), dress: song.as_ref().map_or(String::new(), |s| s.dress.clone()), song: shown }));
    };
    app.songs.lock().unwrap().save();
    done
}

#[test]
fn who_the_buttons_are_for() {
    let known = |id: &str| id.contains("spotify") || id.contains("sonora");
    let pick = |all: &[(&str, bool)], last: &str| meant(&all.iter().map(|s| (s.0.to_string(), s.1)).collect::<Vec<_>>(), last, known);
    let (spotify, sonora, video, fox) = ("spotifyab.spotifymusic_zpd!spotify", "sonora.exe", "chrome", "308046b0af4a39cb");
    assert_eq!(pick(&[(video, true), (spotify, false)], "Spotify.exe"), Some(1), "a video does not get the button that is for music");
    assert_eq!(pick(&[(spotify, false), (sonora, true)], "Spotify.exe"), Some(1), "what plays goes first");
    assert_eq!(pick(&[(sonora, true), (spotify, true)], "Spotify.exe"), Some(1));
    assert_eq!(pick(&[(sonora, false), (spotify, false)], "Spotify.exe"), Some(1), "goes on with the one that was on");
    assert_eq!(pick(&[(video, true), (sonora, false)], ""), Some(1), "nothing was on since the start");
    assert_eq!(pick(&[(spotify, false), (fox, true)], "Firefox.exe"), Some(1));
    assert_eq!(pick(&[(fox, true), (spotify, false)], "Spotify.exe"), Some(1));
    assert_eq!(pick(&[(video, true)], "Spotify.exe"), None);
    assert_eq!(pick(&[], ""), None);
}

#[test]
fn covers_come_late() {
    let (mut s, a, b) = (Sleeve::default(), Some([1; 44]), Some([2; 44]));
    assert_eq!(s.look("x".into(), || None), None);
    assert_eq!(s.look("x".into(), || a), a);
    assert_eq!(s.look("x".into(), || panic!("not every time")), a);
    assert_eq!(s.look("x".into(), || b), b, "the right one, at last");
    assert_eq!(s.look("y".into(), || None), None, "never the one of another song");
}

#[test]
fn what_to_wear() {
    for (artist, look) in [("Kanye West", "kanye"), ("JAY-Z & Kanye West", "kanye+jay"), ("The Throne", "throne+jay"), ("¥$, Ty Dolla $ign", "vultures+ty"), ("¥$", "vultures+ty"), ("Kids See Ghosts", "kanye+cudi"), ("Ye", "ye"),
        ("Ye, Ty Dolla $ign", "ye+ty"), ("Someone feat. Ye", "ye"), ("", ""), ("Yeah Yeah Yeahs", ""), ("Yeat", "")] { assert_eq!(dress(artist, "Ye", ""), look, "{artist}") }
    for (album, look) in [("The College Dropout", "dropout"), ("Late Registration (Deluxe)", "late"), ("Graduation", "graduation"), ("808s & Heartbreak", "heartbreak"),
        ("My Beautiful Dark Twisted Fantasy", "fantasy"), ("Watch the Throne (Deluxe)", "throne+jay"), ("Yeezus", "yeezus"), ("The Life of Pablo", "pablo"), ("ye", "kanye"),
        ("KIDS SEE GHOSTS", "kanye+cudi"), ("Donda (Deluxe)", "donda"), ("VULTURES 1", "vultures+ty"), ("VULTURES 2", "vultures+ty"), ("BULLY", "ye")] {
        assert_eq!((dress("Kanye West", "x", album), dress("Ye", "x", album)), (look.into(), look.into()), "{album}");
    }
    for (artist, title, album, look) in [
        ("Kanye West, JAY-Z", "x", "The College Dropout", "dropout+jay"), ("Kanye West", "Song (feat. JAY-Z, Rick Ross & Nicki Minaj)", "My Beautiful Dark Twisted Fantasy", "fantasy+jay+ross"),
        ("¥$, Ye, Ty Dolla $ign", "Song (feat. Travis Scott)", "VULTURES 1", "vultures+ty+travis"), ("Someone", "Song (feat. Kanye West)", "Graduation", "kanye"), ("Vitamin C", "Graduation", "Graduation", ""), ("Kanye West", "x", "Jesus Is King", "kanye"),
        ("Drake & 21 Savage", "x", "", "drake"), ("Future feat. Drake", "x", "", "future+drake"), ("Drake, Kanye West, Lil Wayne, Eminem", "x", "", "kanye+drake+wayne+eminem"), ("Eminem", "Song (feat. Rihanna)", "", "eminem"),
        ("Drake", "Song (feat. Kanye West)", "", "kanye+drake"), ("Drake", "Song (feat. Ye)", "", "ye+drake"), ("Drake & Ye", "x", "", "ye+drake"), ("Drake, Future", "Song (feat. Future)", "", "drake+future"),
        ("Someone", "Song (with Drake & Another)", "", "drake"), ("Someone", "Song [ft. Frank Ocean]", "", "ocean"), ("Someone", "Song ft. Frank Ocean", "", "ocean"), ("Someone", "Song featuring Big Sean and 2 Chainz", "", "sean+chainz"),
        ("Tyler, The Creator", "Song (feat. Frank Ocean)", "", "tyler+ocean"), ("A, Tyler, The Creator, B", "x", "", "tyler"), ("Donald Glover", "x", "", "gambino"), ("Pusha T", "x", "", "pusha"),
        ("Chief Keef", "x", "", "keef"), ("King Von", "x", "", "von"), ("Travis Scott; Kendrick Lamar", "x", "", "travis+kendrick"), ("Michael Jackson", "x", "", "michael"),
        ("Michael Jackson", "Smooth Criminal", "Bad (Remastered)", "michael"), ("Michael Jackson", "Black or White", "Dangerous", "michael"), ("Michael Jackson", "They Don't Care About Us", "HIStory", "michael"), ("Michael Jackson", "Beautiful Ben", "", "michael"),
        ("Michael Jackson", "Billie Jean", "Thriller", "thriller"), ("Michael Jackson", "Billie Jean (Official Video)", "", "thriller"), ("Michael Jackson", "Don’t Stop ’Til You Get Enough", "Number Ones", "thriller"), ("Michael Jackson", "x", "Off the Wall", "thriller"),
        ("Michael Jackson", "Ben - Single Version", "", "thriller"), ("Paul McCartney, Michael Jackson", "Say, Say, Say", "", "thriller"), ("The Jackson 5", "ABC", "", "thriller"), ("Someone", "Thriller", "Thriller", ""), ("Håkan Hellström", "x", "", "hakan"),
        ("HÅKAN HELLSTRÖM", "Song (feat. Veronica Maggio)", "", "hakan+veronica"), ("Rick Ross", "Song (feat. Drake, Chief Keef)", "", "ross+drake+keef"),
        ("Someone", "Past, Present, Future", "", ""), ("Someone", "Drake", "", ""), ("Someone", "Left (Future)", "", ""), ("Someone", "Dancing with Drake", "", ""), ("Someone", "Gift Future", "", ""), ("Billy Ocean", "x", "", ""), ("Nick Drake", "Pink Moon", "", ""), ("Drake Bell", "x", "", ""),
        ("J. Cole", "x", "", "cole"), ("Drake", "First Person Shooter (feat. J. Cole)", "For All The Dogs", "dogs+cole"), ("Drake", "Headlines", "Take Care (Deluxe)", "takecare"), ("Drake", "Hotline Bling (Official Video)", "", "views"),
        ("Drake", "x", "Nothing Was The Same", "nothing"), ("Drake", "x", "If You’re Reading This It’s Too Late", "views"), ("Drake, Future", "x", "What A Time To Be Alive", "views+future"), ("Drake", "x", "Certified Lover Boy", "drake"), ("Drake & 21 Savage", "x", "Her Loss", "dogs"),
        ("PARTYNEXTDOOR, Drake", "NOKIA", "$ome $exy $ongs 4 U", "iceman"), ("Drake", "x", "ICEMAN", "iceman"), ("Someone", "Over (feat. Drake)", "Views", "drake"), ("Drake", "Overdrive", "", "drake"), ("Someone", "One Dance", "Views", ""),
        ("Kendrick Lamar", "x", "Mr. Morale & The Big Steppers", "morale"), ("Kendrick Lamar, SZA", "luther", "GNX", "kendrick"), ("Kanye West, Drake", "Forever", "", "kanye+takecare")] {
        assert_eq!(dress(artist, title, album), look, "{artist}: {title}");
    }
}
