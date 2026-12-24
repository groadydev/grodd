//! Songs in a browser. It tells the system what it plays, but says that all of it is
//! music, so a song has to be told from other videos by what is known about it.
#![cfg_attr(target_os = "macos", allow(dead_code))] // browsers do not tell there
use crate::sound::dress;

const BROWSERS: [(&str, &str); 14] = [
    ("chrome.exe", "Chrome"), ("msedge.exe", "Edge"), ("firefox.exe", "Firefox"), ("brave.exe", "Brave"), ("opera.exe", "Opera"), ("vivaldi.exe", "Vivaldi"),
    ("zen.exe", "Zen"), ("arc.exe", "Arc"), ("librewolf.exe", "LibreWolf"), ("waterfox.exe", "Waterfox"), ("floorp.exe", "Floorp"),
    ("chromium*", "Chromium"), ("firefox-*", "Firefox"), ("microsoft-edge*", "Edge"), // on Linux
];
/// Longer than this, in seconds, is something else: a mix, a show or a podcast.
const LONGEST: f64 = 15.0 * 60.0;
const LONGEST_ON_ALBUM: f64 = 30.0 * 60.0;

/// What people write next to the name of a song.
const SIGNS: [&str; 19] = [
    "official video", "official audio", "official music video", "official lyric", "official visuali", "official hd video", "official 4k video", "music video", "lyric video", "lyrics video", "(lyrics", "[lyrics",
    "(audio)", "[audio]", "(visuali", "[visuali", "officiell video", "officiell musikvideo", "musikvideo",
];
const NOT_SONGS: [&str; 12] = ["trailer", "teaser", "reaction", "reacts", "interview", "behind the scenes", "making of", "podcast", "episode", "gameplay", "tutorial", "how to "];

/// The name of this browser, if it is one.
pub fn name(exe: &str) -> Option<&'static str> {
    BROWSERS.iter().find(|b| crate::watch::is_program(b.0, exe)).map(|b| b.1)
}

/// Letters and digits only, to compare names.
fn bare(text: &str) -> String { text.chars().filter(|c| c.is_alphanumeric()).flat_map(char::to_lowercase).collect() }

fn ending<'a>(text: &'a str, end: &str) -> Option<&'a str> {
    let at = text.len().checked_sub(end.len())?;
    (text.is_char_boundary(at) && text[at..].eq_ignore_ascii_case(end)).then(|| text[..at].trim())
}

/// "Song (Official Video) [4K]" is "Song". Other things in brackets stay.
fn clean(title: &str) -> String {
    let extra = |text: &str| {
        let low = text.to_lowercase();
        low.split(|c: char| !c.is_alphanumeric()).any(|w| ["official", "officiell", "video", "musikvideo", "audio", "lyric", "lyrics", "visualizer", "visualiser", "hd", "hq", "4k"].contains(&w))
    };
    let mut out = title.split(" | ").enumerate().filter(|(i, part)| *i == 0 || !extra(part)).map(|(_, part)| part).collect::<Vec<_>>().join(" | ");
    for (open, close) in [('(', ')'), ('[', ']')] {
        let mut from = 0;
        while let Some(a) = out[from..].find(open).map(|a| a + from) {
            let Some(b) = out[a..].find(close).map(|b| a + b) else { break };
            if extra(&out[a..b]) { out.replace_range(a..=b, "") } else { from = b }
        }
    }
    let out = out.split_whitespace().collect::<Vec<_>>().join(" ");
    if out.is_empty() { title.trim().into() } else { out }
}

/// The title and artist when this is a song. On YouTube the artist is whoever put it
/// there. The length is in seconds, 0 when it is not known.
pub fn song(title: &str, artist: &str, album: &str, length: f64) -> Option<(String, String)> {
    let (title, by) = (title.trim(), artist.trim());
    if title.is_empty() || by.is_empty() { return None }
    // YouTube makes these channels itself, out of albums.
    let topic = ending(by, " - Topic");
    if topic.is_some() || !album.trim().is_empty() {
        return (length <= LONGEST_ON_ALBUM).then(|| (title.into(), topic.unwrap_or(by).into()));
    }
    let low = title.to_lowercase();
    // A page that tells nothing itself gets its address in place of an artist.
    let page = !by.contains(' ') && [".com", ".tv", ".net", ".org", ".se"].iter().any(|end| ending(by, end).is_some());
    if page || length > LONGEST || NOT_SONGS.iter().any(|n| low.contains(n)) { return None }
    let vevo = ending(by, "VEVO").filter(|n| !n.is_empty());
    let channel = match vevo {
        // "KanyeWest" is "Kanye West".
        Some(n) => n.chars().fold(String::new(), |mut out, c| {
            if c.is_uppercase() && out.chars().last().is_some_and(char::is_lowercase) { out.push(' ') }
            out.push(c);
            out
        }),
        None => by.to_string(),
    };
    let parts = [" - ", " – ", " — "].iter().find_map(|dash| title.split_once(dash)).filter(|(a, b)| !a.trim().is_empty() && !b.trim().is_empty());
    let plain = bare(&channel);
    let own = parts.is_some_and(|(a, _)| plain.chars().count() > 1 && bare(a).starts_with(&plain));
    let sure = vevo.is_some() || own || SIGNS.iter().any(|s| low.contains(s));
    if !sure && dress(&channel, "", "").is_empty() { return None }
    Some(match parts.filter(|_| sure) {
        Some((a, b)) => (clean(b), a.trim().into()),
        None => (clean(title), channel),
    })
}

#[test]
fn knows_a_song_from_a_video() {
    let is = |title: &str, by: &str, album: &str, length: f64| song(title, by, album, length).map(|(t, a)| format!("{a}: {t}")).unwrap_or_default();
    for (title, by, album, length, want) in [
        // Spotify, YouTube Music and the like name the album.
        ("Jag kommer", "Veronica Maggio", "Satan i gatan", 202.0, "Veronica Maggio: Jag kommer"), ("Runaway (feat. Pusha T)", "Kanye West", "MBDTF", 0.0, "Kanye West: Runaway (feat. Pusha T)"),
        ("A whole show", "Someone", "The show", 5400.0, ""),
        // YouTube.
        ("Drake - God's Plan", "Drake", "", 356.0, "Drake: God's Plan"), ("Kanye West - Stronger (Official Music Video)", "KanyeWestVEVO", "", 266.0, "Kanye West: Stronger"),
        ("Stronger", "KanyeWestVEVO", "", 266.0, "Kanye West: Stronger"), ("Stronger", "Kanye West - Topic", "", 312.0, "Kanye West: Stronger"), ("The Interview Episode", "Someone - Topic", "", 100.0, "Someone: The Interview Episode"),
        ("Someone – Song [Official Video] (Live) [4K]", "Some Records", "", 200.0, "Someone: Song (Live)"), ("Song | Official Video", "TylerTheCreatorVEVO", "", 200.0, "Tyler The Creator: Song"),
        ("Håkan Hellström - Du är snart där (Officiell video)", "Håkan Hellström", "", 240.0, "Håkan Hellström: Du är snart där"), ("Someone, Other - Song (Lyrics)", "7clouds", "", 200.0, "Someone, Other: Song"),
        ("Not Like Us", "Kendrick Lamar", "", 274.0, "Kendrick Lamar: Not Like Us"), ("(Official Video)", "SomeoneVEVO", "", 200.0, "Someone: (Official Video)"),
        // Other things.
        ("I built a house", "Some Channel", "", 600.0, ""), ("Minecraft - Part 4", "Some Channel", "", 900.0, ""), ("GTA 6 - Official Trailer", "Rockstar Games", "", 91.0, ""), ("Drake - Interview", "Drake", "", 500.0, ""),
        ("Someone - Song (Official Video) REACTION", "Some Channel", "", 700.0, ""), ("Lofi mix (music video)", "Some Channel", "", 7200.0, ""), ("A stream", "twitch.tv", "", 0.0, ""), ("Song (Official Video)", "www.youtube.com", "", 0.0, ""),
        ("", "Someone", "Album", 0.0, ""), ("Song", "", "Album", 0.0, ""), ("ÅÄÖ", "ÅÄÖ", "", 10.0, ""),
    ] { assert_eq!(is(title, by, album, length), want, "{title} by {by}") }
    assert_eq!((name("Chrome.exe"), name("spotify.exe")), (Some("Chrome"), None));
}
