//! Turns the cover of a song into 44 by 44 pixels that are on or off. Some albums have a
//! drawing of their own instead, from design/covers.
use scene::{Cover, COVER};
use unicode_normalization::UnicodeNormalization;
use windows::Graphics::Imaging::*;
use windows::Media::Control::GlobalSystemMediaTransportControlsSessionMediaProperties as About;
use windows_core::Result;

const N: usize = COVER as usize;

/// Made by tools/covers.js: for each album the artist, its names, and the drawing. A name
/// that ends in * may go on.
const DRAWN: &str = include_str!("covers.txt");
/// Who made them. The first of each is what the list calls them.
const ARTISTS: [&[&str]; 7] = [
    &["ye", "kanye west", "kanye", "¥$", "kids see ghosts", "the throne"], &["gambino", "childish gambino", "donald glover"], &["travis", "travis scott", "travi$ scott", "jackboys", "huncho jack"],
    &["veronica", "veronica maggio"], &["hakan", "håkan hellström", "hakan hellstrom"], &["kent"], &["michael", "michael jackson"],
];

/// The drawing of an album, if it has one.
pub fn drawn(artist: &str, album: &str) -> Option<Cover> {
    let mut artist = artist.nfc().collect::<String>().to_lowercase();
    for between in [" feat. ", " feat ", " ft. ", " featuring ", " with ", " x ", " and ", ";", "/", "&", "+", "("] { artist = artist.replace(between, ",") }
    let by = |who: &str| ARTISTS.iter().find(|a| a[0] == who).is_some_and(|a| artist.split(',').any(|n| a[(a.len() > 1 && a[0] != "ye") as usize..].contains(&n.trim())));
    let plain = |text: &str| text.nfc().filter(|c| c.is_alphanumeric()).collect::<String>().to_lowercase();
    // As it is, without what is in brackets, and without the kind of release.
    let whole = plain(album);
    let mut bare = plain(album.split(['(', '[']).next().unwrap_or(""));
    let mut names = vec![whole, bare.clone()];
    while let Some(less) = ["deluxe", "edition", "remastered", "remaster", "version", "expanded", "explicit"].iter().find_map(|w| bare.strip_suffix(w)) { bare = less.into() }
    names.push(bare);
    names.iter().filter(|n| !n.is_empty()).find_map(|name| DRAWN.lines().find_map(|line| {
        let (who, rest) = line.split_once('\t')?;
        let (known, picture) = rest.split_once('\t')?;
        let same = known.split('|').any(|k| k.strip_suffix('*').map_or(k == name, |start| name.starts_with(start)));
        if !same || !by(who) || picture.len() != 11 * N { return None }
        let mut out = [0; N];
        for (y, row) in out.iter_mut().enumerate() { *row = u64::from_str_radix(&picture[y * 11..][..11], 16).ok()? }
        Some(out)
    }))
}

/// The cover a music app gives Windows, if it does.
pub fn of(about: &About) -> Result<Cover> {
    let picture = BitmapDecoder::CreateAsync(&about.Thumbnail()?.OpenReadAsync()?.join()?)?.join()?;
    let (w, h) = (picture.PixelWidth()?.max(1), picture.PixelHeight()?.max(1));
    let less = (640.0 / w.max(h) as f64).min(1.0);
    let small = |n: u32| ((n as f64 * less) as u32).max(1);
    let size = BitmapTransform::new()?;
    size.SetScaledWidth(small(w))?;
    size.SetScaledHeight(small(h))?;
    size.SetInterpolationMode(BitmapInterpolationMode::Fant)?;
    let pixels = picture.GetPixelDataTransformedAsync(BitmapPixelFormat::Bgra8, BitmapAlphaMode::Premultiplied, &size,
        ExifOrientationMode::IgnoreExifOrientation, ColorManagementMode::DoNotColorManage)?.join()?.DetachPixelData()?;
    let grey = pixels.as_chunks::<4>().0.iter().map(|[b, g, r, _]| 0.114 * *b as f32 + 0.587 * *g as f32 + 0.299 * *r as f32).collect::<Vec<_>>();
    simplify(&grey, small(w) as usize, small(h) as usize).ok_or(windows_core::Error::empty())
}

/// The square with the cover in it. Spotify puts its own name under the cover, and
/// one plain colour around both.
fn inside(grey: &[f32], w: usize, h: usize) -> (usize, usize, usize) {
    let side = w.min(h);
    if w == h && w >= 100 {
        let (edge, tall) = (w * 33 / 300, w * 234 / 300);
        let plain = |from: usize, to: usize| (0..h).all(|y| (from..to).all(|x| (grey[y * w + x] - grey[0]).abs() < 3.0));
        if plain(0, edge - 1) && plain(w - edge + 1, w) && (tall + 1..tall + 4).all(|y| (0..w).all(|x| (grey[y * w + x] - grey[0]).abs() < 3.0)) { return (edge, 0, tall) }
    }
    ((w - side) / 2, (h - side) / 2, side)
}

/// Like a poster: black, white, and dots for what is in between. More shades than that
/// turn into noise at this size.
fn simplify(grey: &[f32], w: usize, h: usize) -> Option<Cover> {
    const M: usize = 2 * N;
    if w == 0 || h == 0 || grey.len() < w * h { return None }
    let (left, top, side) = inside(grey, w, h);
    // Twice the size first, each the average of what it covers.
    let span = |i: usize| { let from = i * side / M; from..((i + 1) * side).div_ceil(M).max(from + 1).min(side) };
    let big: Vec<f32> = (0..M * M).map(|i| {
        let (x, y) = (span(i % M), span(i / M));
        y.clone().map(|v| grey[(top + v) * w + left..][x.clone()].iter().sum::<f32>()).sum::<f32>() / (x.len() * y.len()) as f32
    }).collect();
    // The middle one of 25 neighbours: small details go, edges stay sharp.
    let calm = |x: usize, y: usize| {
        let near = |i: usize, d: usize| (i + d).saturating_sub(2).min(M - 1);
        let mut all: [f32; 25] = std::array::from_fn(|i| big[near(y, i / 5) * M + near(x, i % 5)]);
        *all.select_nth_unstable_by(12, f32::total_cmp).1
    };
    let small: Vec<f32> = (0..N * N).map(|i| {
        let (x, y) = (i % N * 2, i / N * 2);
        (calm(x, y) + calm(x + 1, y) + calm(x, y + 1) + calm(x + 1, y + 1)) / 4.0
    }).collect();
    let mut sorted = small.clone();
    sorted.sort_by(f32::total_cmp);
    let (dark, light) = (sorted[N * N / 33], sorted[N * N - 1 - N * N / 33]);
    // The border that splits it into the two most different parts, and how far from it
    // still counts as in between.
    let (mut border, mut between, mut best) = (127.5, 0.0, 0.0);
    if light - dark >= 24.0 { // or it is one plain colour
        for step in 1..80 {
            let at = dark + (light - dark) * step as f32 / 80.0;
            let split = sorted.partition_point(|v| *v <= at);
            let mean = |part: &[f32]| part.iter().map(|v| v.clamp(dark, light)).sum::<f32>() / part.len().max(1) as f32;
            let (low, high) = (mean(&sorted[..split]), mean(&sorted[split..]));
            let apart = high - low;
            let score = split as f32 * (N * N - split) as f32 * apart * apart;
            if score > best { (border, between, best) = ((low + high) / 2.0, 0.18 * apart, score) }
        }
    }
    Some(std::array::from_fn(|y| (0..N).filter(|x| {
        let v = small[y * N + x];
        v > border + between || v > border - between && (x + y) % 2 == 0
    }).fold(0, |row, x| row | 1 << x)))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn draw(w: usize, h: usize, at: impl Fn(usize, usize) -> f32) -> Vec<f32> { (0..w * h).map(|i| at(i % w, i / w)).collect() }
    fn lit(c: &Cover) -> u32 { c.iter().map(|r| r.count_ones()).sum() }

    #[test]
    fn has_drawings() {
        assert!(DRAWN.lines().count() >= 90);
        for line in DRAWN.lines() {
            let (who, rest) = line.split_once('\t').unwrap();
            let name = rest.split(['*', '|', '\t']).next().unwrap();
            let by = ARTISTS.iter().find(|a| a[0] == who).unwrap();
            assert!(drawn(by[(by.len() > 1) as usize], name).is_some(), "{line}");
        }
        for (artist, albums) in [
            ("Kanye West", &["The College Dropout", "Late Registration", "Late Orchestration", "Graduation", "808s & Heartbreak", "My Beautiful Dark Twisted Fantasy", "Watch The Throne (Deluxe)", "Yeezus", "The Life Of Pablo", "ye", "KIDS SEE GHOSTS", "JESUS IS KING", "Donda", "Donda (Deluxe)", "DONDA 2", "VULTURES 1", "VULTURES 2", "BULLY", "BULLY - DELUXE"][..]),
            ("Childish Gambino", &["Camp", "Camp (Deluxe Edition)", "\"Awaken, My Love!\"", "Because the Internet", "Kauai", "Atavista", "3.15.20", "Bando Stone and The New World"]),
            ("Travis Scott", &["Rodeo", "Birds In The Trap Sing McKnight", "Huncho Jack, Jack Huncho", "ASTROWORLD", "JACKBOYS", "UTOPIA", "DAYS BEFORE RODEO", "JACKBOYS 2"]),
            ("Veronica Maggio", &["Vatten och bröd", "Och vinnaren är...", "Satan i gatan (Bonus Version)", "Handen i fickan fast jag bryr mig", "Nöjd?", "Den första är alltid gratis", "Fiender är tråkigt", "Och som vanligt händer det något hemskt", "Sciura"]),
            ("Håkan Hellström", &["Känn ingen sorg för mig Göteborg", "Det är så jag säger det", "Ett kolikbarns bekännelser", "Nåt gammalt, nåt nytt, nåt lånat, nåt blått", "Luften bor i mina steg", "För sent för Edelweiss", "Samlade singlar! 2000-2010", "PS. lycka till i kväll", "2 steg från paradise (Deluxe Version)", "Way Out West 2010", "Det kommer aldrig va över för mig", "1974", "Du gamla du fria", "Illusioner", "Rampljus", "Poetiska försök", "Gå för glory (Remix EP)", "Svensk Rost"]),
            ("Kent", &["Kent", "Verkligen", "Isola (English Version)", "Hagnesta Hill", "B-sidor 95 - 00", "Vapen & ammunition", "The Hjärta & Smärta EP", "Du & jag döden", "Tillbaka Till Samtiden", "Röd", "En plats i solen", "Jag är inte rädd för mörkret", "Tigerdrottningen", "Då Som Nu För Alltid", "Best Of"]),
            ("Michael Jackson", &["Got To Be There", "Ben", "Music & Me", "Forever, Michael", "Off the Wall", "Thriller", "Thriller 25 Super Deluxe Edition", "Farewell My Summer Love", "Looking Back To Yesterday", "Bad (Remastered)", "Bad 25th Anniversary", "Dangerous", "HIStory - PAST, PRESENT AND FUTURE - BOOK I", "BLOOD ON THE DANCE FLOOR/ HIStory In The Mix", "Invincible", "Number Ones", "The Essential Michael Jackson", "Michael Jackson's This Is It", "Michael", "Immortal", "XSCAPE", "Scream", "Michael: Songs From The Motion Picture", "Love Songs", "Gold"]),
        ] { for album in albums { assert!(drawn(artist, album).is_some(), "{artist}: {album}") } }
        // Each its own, whoever else is on it.
        assert_ne!(drawn("Ye", "Donda"), drawn("Ye", "Donda 2"));
        assert_ne!(drawn("Ye", "BULLY"), drawn("Ye", "BULLY (Deluxe)"));
        assert_ne!(drawn("Michael Jackson", "Bad"), drawn("Michael Jackson", "Bad 25th Anniversary"));
        assert_ne!(drawn("Michael Jackson", "Michael"), drawn("Michael Jackson", "Michael: Songs From The Motion Picture"));
        assert_ne!(drawn("Michael Jackson", "HIStory"), drawn("Michael Jackson", "Blood on the Dance Floor: HIStory in the Mix"));
        assert_eq!(drawn("JAY-Z & Kanye West", "Watch the Throne"), drawn("The Throne", "Watch The Throne"));
        assert!(drawn("¥$, Ye, Ty Dolla $ign", "VULTURES 1").is_some() && drawn("JACKBOYS, Travis Scott", "JACKBOYS").is_some() && drawn("ha\u{30a}kan hellstro\u{308}m", "Fo\u{308}r sent fo\u{308}r Edelweiss").is_some());
        for (artist, album) in [("Vitamin C", "Graduation"), ("Kent", "Gold"), ("Yeah", "ye"), ("Kent Someone", "Kent"), ("Ye", ""), ("Ye", "()"), ("Ye", "Yes"), ("Michael Jackson", "Benjamin"), ("", "Kent")] { assert_eq!(drawn(artist, album), None, "{artist}: {album}") }
    }

    #[test]
    fn simplifies() {
        let half = simplify(&draw(300, 300, |x, _| if x < 150 { 90.0 } else { 140.0 }), 300, 300).unwrap();
        assert!(half.iter().all(|r| *r == !0 << 22 & (1 << 44) - 1), "low contrast becomes black and white");
        assert_eq!(lit(&simplify(&draw(64, 64, |_, _| 0.0), 64, 64).unwrap()), 0);
        assert_eq!(lit(&simplify(&draw(64, 64, |_, _| 255.0), 64, 64).unwrap()), 44 * 44);
        let ramp = lit(&simplify(&draw(200, 200, |x, _| x as f32), 200, 200).unwrap());
        assert!((700..1200).contains(&ramp), "{ramp}");
        for (w, h) in [(1, 1), (7, 3), (43, 44), (640, 360), (360, 640)] { assert!(simplify(&draw(w, h, |x, y| ((x * y) % 256) as f32), w, h).is_some()) }
        assert_eq!(simplify(&[], 0, 0), None);
        assert_eq!(simplify(&[1.0], 5, 5), None);
    }

    #[test]
    fn finds_the_cover_inside() {
        let framed = draw(300, 300, |x, y| if (33..267).contains(&x) && y < 234 { ((x * 7 + y * 13) % 256) as f32 } else if y > 250 && (60..200).contains(&x) { 255.0 } else { 20.0 });
        assert_eq!(inside(&framed, 300, 300), (33, 0, 234));
        assert_eq!(inside(&draw(300, 300, |x, y| ((x * 7 + y * 13) % 256) as f32), 300, 300), (0, 0, 300));
        assert_eq!(inside(&draw(640, 360, |_, _| 0.0), 640, 360), (140, 0, 360));
    }
}
