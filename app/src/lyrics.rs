//! The words of a song: from a file beside it, from what was found before, from its own tags, or from lrclib.net, a free
//! collection that everybody can use. That one is only asked while the words are to be seen, and only if it may be; it
//! is told the artist, the title and how long the song is.

use crate::library::Track;
use lofty::file::TaggedFileExt;
use lofty::tag::ItemKey;
use mixtape_player::guard::guarded;
use serde::Deserialize;
use sha2::{Digest, Sha256};
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

#[derive(Clone, Debug, PartialEq)]
pub struct Line {
    pub at: f64,
    /// Nothing: for a while there is only music.
    pub text: String,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Sheet {
    pub lines: Vec<Line>,
    /// It is known when each is sung.
    pub timed: bool,
}

/// One of several that are there for a song.
#[derive(Clone, Debug, PartialEq)]
pub struct Other {
    pub title: String,
    pub album: String,
    pub seconds: f64,
    pub timed: bool,
    pub text: String,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Answer {
    Found(Sheet),
    /// Nobody has it.
    Nothing,
    /// It isn't here, and the internet mustn't be asked.
    NotAsked,
    /// The internet didn't answer.
    Unheard,
}

/// That nothing was found is believed for so long.
const BELIEVED: Duration = Duration::from_secs(3 * 24 * 3600);

/// Where words that were found are kept: here, and by the other Mixtape, which is only read.
#[derive(Clone, Debug)]
pub struct Kept {
    pub here: PathBuf,
    pub other: Option<PathBuf>,
}

/// A name for the file that a song's words are kept in. The other Mixtape makes the same.
fn name(song: &Track) -> String {
    let (artist, title) = (song.artist.trim().to_lowercase(), song.title.trim().to_lowercase());
    hash(&format!("{artist}\u{1f}{title}\u{1f}{}", song.seconds as i64))
}

/// What a song's own shift is kept by: however long it is said to be.
pub fn song_key(song: &Track) -> String {
    let plain = |s: &str| s.to_lowercase().split_whitespace().collect::<Vec<_>>().join(" ");
    hash(&format!("{}\u{1f}{}", plain(&song.artist), plain(&song.title)))
}

fn hash(s: &str) -> String {
    Sha256::digest(s.as_bytes()).iter().take(10).map(|b| format!("{b:02x}")).collect()
}

/// Takes its time. `again`: ask the internet even if it had nothing lately. `wanted` is asked once more before that.
pub fn find(song: &Track, kept: &Kept, online: bool, again: bool, wanted: &dyn Fn() -> bool) -> Answer {
    let file = name(song) + ".lrc";
    let is_chosen = |folder: &Path| folder.join(format!("{file}.chosen")).exists();
    let folders = || [Some(&kept.here), kept.other.as_ref()].into_iter().flatten();
    // One that somebody chose comes before all; then the file beside the song.
    let beside = song.path.with_extension("lrc");
    let first = folders().find(|f| is_chosen(f)).map(|f| f.join(&file));
    if let Some(sheet) = first.into_iter().chain([beside]).find_map(|f| parse(&read(&f)?, song.seconds)) {
        return Answer::Found(sheet);
    }
    let mut nothing = false;
    for folder in folders() {
        let Some(text) = read(&folder.join(&file)) else { continue };
        if let Some(when) = text.strip_prefix("#none") {
            let when = Duration::from_secs(when.trim().parse().unwrap_or(0));
            nothing |= !again && SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default().saturating_sub(when) < BELIEVED;
        } else if let Some(sheet) = parse(&text, song.seconds) {
            return Answer::Found(sheet);
        }
    }
    if let Some(sheet) = inside(&song.path).and_then(|t| parse(&t, song.seconds)) {
        return Answer::Found(sheet);
    }
    if nothing || song.title.trim().is_empty() || song.artist.trim().is_empty() {
        return Answer::Nothing;
    }
    if !online {
        return Answer::NotAsked;
    }
    #[derive(Deserialize)]
    #[serde(rename_all = "camelCase")]
    struct Said {
        synced_lyrics: Option<String>,
        plain_lyrics: Option<String>,
    }
    let long = if song.seconds > 0.0 { format!("&duration={}", song.seconds.round()) } else { String::new() };
    let asked = format!("/api/get?artist_name={}&track_name={}{long}", escaped(song.artist.trim()), escaped(song.title.trim()));
    let text = match ask(&asked, wanted) {
        Ok((200, body)) => match serde_json::from_slice::<Said>(&body) {
            Ok(said) => [said.synced_lyrics, said.plain_lyrics].into_iter().flatten().find(|t| !t.trim().is_empty()),
            Err(_) => return Answer::Unheard,
        },
        Ok((404, _)) => None,
        _ => return Answer::Unheard,
    };
    let sheet = text.as_ref().and_then(|t| parse(t, song.seconds));
    let now = SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default().as_secs();
    keep(&kept.here, &file, &text.filter(|_| sheet.is_some()).unwrap_or_else(|| format!("#none {now}")));
    sheet.map_or(Answer::Nothing, Answer::Found)
}

/// All that there are on the internet for a song, the one with the nearest length first. None if it didn't answer.
pub fn others(song: &Track) -> Option<Vec<Other>> {
    #[derive(Deserialize)]
    #[serde(default, rename_all = "camelCase")]
    #[derive(Default)]
    struct Said {
        track_name: Option<String>,
        album_name: Option<String>,
        duration: Option<f64>,
        instrumental: Option<bool>,
        synced_lyrics: Option<String>,
        plain_lyrics: Option<String>,
    }
    let asked = format!("/api/search?track_name={}&artist_name={}", escaped(song.title.trim()), escaped(song.artist.trim()));
    let (200, body) = ask(&asked, &|| true).ok()? else { return None };
    let said: Vec<Said> = serde_json::from_slice(&body).ok()?;
    let mut all: Vec<Other> = vec![];
    for s in said.into_iter().filter(|s| s.instrumental != Some(true)) {
        let Some(text) = [s.synced_lyrics, s.plain_lyrics].into_iter().flatten().find(|t| !t.trim().is_empty()) else { continue };
        let Some(sheet) = parse(&text, 0.0) else { continue };
        let seconds = s.duration.unwrap_or(0.0);
        // The same words are there once for each album they were on.
        if all.iter().any(|o| o.timed == sheet.timed && o.text.len() == text.len() && (o.seconds - seconds).abs() < 1.0) {
            continue;
        }
        all.push(Other { title: s.track_name.unwrap_or_default(), album: s.album_name.unwrap_or_default(), seconds, timed: sheet.timed, text });
    }
    let away = |o: &Other| if song.seconds > 0.0 { (o.seconds - song.seconds).abs() } else { 0.0 };
    all.sort_by(|a, b| b.timed.cmp(&a.timed).then(away(a).total_cmp(&away(b))));
    all.truncate(8);
    Some(all)
}

/// From now on these are the song's words.
pub fn choose(song: &Track, kept: &Kept, text: &str) {
    let file = name(song) + ".lrc";
    keep(&kept.here, &file, text);
    keep(&kept.here, &format!("{file}.chosen"), "");
}

fn keep(folder: &Path, file: &str, text: &str) {
    let _ = std::fs::create_dir_all(folder);
    crate::settings::write(&folder.join(file), text.as_bytes());
}

/// A text, however it was written.
fn read(file: &Path) -> Option<String> {
    let bytes = std::fs::read(file).ok().filter(|b| b.len() < 1 << 20)?;
    let wide = |b: &[u8], from: fn([u8; 2]) -> u16| String::from_utf16_lossy(&b.as_chunks::<2>().0.iter().map(|c| from(*c)).collect::<Vec<_>>());
    Some(match &bytes[..] {
        [0xff, 0xfe, rest @ ..] => wide(rest, u16::from_le_bytes),
        [0xfe, 0xff, rest @ ..] => wide(rest, u16::from_be_bytes),
        [0xef, 0xbb, 0xbf, rest @ ..] => String::from_utf8_lossy(rest).into_owned(),
        // What isn't UTF-8 is an old Windows file: each byte a letter.
        all => String::from_utf8(all.to_vec()).unwrap_or_else(|_| all.iter().map(|b| *b as char).collect()),
    })
}

pub fn inside(song: &Path) -> Option<String> {
    if crate::wma::is_wma(song) {
        return crate::wma::tags(song).map(|w| w.lyrics).filter(|t| !t.is_empty());
    }
    let file = guarded(|| lofty::read_from_path(song).ok()).flatten()?;
    let words = |key: ItemKey| file.tags().iter().find_map(|t| t.get_string(key)).filter(|t| !t.trim().is_empty()).map(str::to_owned);
    words(ItemKey::Lyrics).or_else(|| words(ItemKey::UnsyncLyrics))
}

/// Lines with the time in front ([01:23.45]), or only lines. None if there is nothing in it.
pub fn parse(text: &str, seconds: f64) -> Option<Sheet> {
    let sheet = parsed(text, false);
    // [00:12:50] is twelve and a half seconds in a song, but in an hour of talk it may be twelve minutes.
    let last = |s: &Sheet| s.lines.last().map_or(0.0, |l| l.at);
    if sheet.timed && seconds > 0.0 && last(&sheet) < seconds / 2.0 {
        let long = parsed(text, true);
        if long.timed && long.lines.len() == sheet.lines.len() && last(&long) > last(&sheet) && last(&long) <= seconds + 30.0 {
            return Some(long);
        }
    }
    Some(sheet).filter(|s| s.lines.iter().any(|l| !l.text.is_empty()))
}

fn parsed(text: &str, hours: bool) -> Sheet {
    let (mut timed, mut plain, mut sooner) = (vec![], vec![], 0.0);
    for line in text.split(['\n', '\r']) {
        let mut rest = line.trim().trim_start_matches('\u{feff}').trim_start();
        let blank = rest.is_empty();
        let mut times = vec![];
        let mut only_tags = false;
        while let Some((tag, after)) = rest.trim_start().strip_prefix('[').and_then(|r| r.split_once(']')) {
            if let Some(at) = time(tag, hours) {
                times.push(at);
            } else if let Some((name, value)) = tag.split_once(':').filter(|_| times.is_empty()) {
                // Who made it and the like; only this one matters: all comes so much sooner.
                if name.trim().eq_ignore_ascii_case("offset") {
                    sooner = value.trim().parse::<f64>().unwrap_or(0.0) / 1000.0;
                }
                only_tags = true;
            } else {
                break; // [Chorus] is something to be read
            }
            rest = after;
        }
        let words = without_times(rest.trim(), hours);
        if !times.is_empty() {
            timed.extend(times.into_iter().map(|at| Line { at, text: words.clone() }));
        } else if !(blank && plain.is_empty()) && !(only_tags && words.is_empty()) {
            plain.push(Line { at: 0.0, text: words });
        }
    }
    if timed.is_empty() {
        while plain.last().is_some_and(|l: &Line| l.text.is_empty()) {
            plain.pop();
        }
        // One empty line between two verses is enough.
        plain.dedup_by(|a, b| a.text.is_empty() && b.text.is_empty());
        return Sheet { lines: plain, timed: false };
    }
    timed.iter_mut().for_each(|l| l.at = (l.at - sooner).max(0.0));
    timed.sort_by(|a, b| a.at.total_cmp(&b.at));
    Sheet { lines: timed, timed: true }
}

/// Some have the time in front of each word too: <00:12.34>.
fn without_times(line: &str, hours: bool) -> String {
    let (mut rest, mut words) = (line, String::new());
    while let Some((before, after)) = rest.split_once('<') {
        words += before;
        match after.split_once('>').filter(|(tag, _)| time(tag, hours).is_some()) {
            Some((_, after)) => rest = after,
            None => {
                words.push('<');
                rest = after;
            }
        }
    }
    words += rest;
    words.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// 1:23, 01:23.45, 1:02:03.4; and 01:23:45, whose end is parts of a second in a song.
fn time(tag: &str, hours: bool) -> Option<f64> {
    let tag = tag.trim().replace(',', ".");
    let parts: Vec<&str> = tag.split(':').map(str::trim).collect();
    if !(2..=3).contains(&parts.len()) || !parts.iter().all(|p| p.starts_with(|c: char| c.is_ascii_digit()) && p.chars().all(|c| c.is_ascii_digit() || c == '.')) {
        return None;
    }
    let numbers: Vec<f64> = parts.iter().map(|p| p.parse().ok()).collect::<Option<_>>()?;
    let at = match numbers[..] {
        [m, s] => m * 60.0 + s,
        [m, s, part] if !hours && !tag.contains('.') => {
            if parts[2].len() > 3 || s >= 60.0 {
                return None;
            }
            m * 60.0 + s + part / 10f64.powi(parts[2].len() as i32)
        }
        [h, m, s] if m < 60.0 && s < 60.0 => h * 3600.0 + m * 60.0 + s,
        _ => return None,
    };
    Some(at).filter(|at| *at < 12.0 * 3600.0)
}

fn escaped(s: &str) -> String {
    s.bytes().map(|b| if b.is_ascii_alphanumeric() || b"-_.~".contains(&b) { (b as char).to_string() } else { format!("%{b:02X}") }).collect()
}

/// One question at a time, with a pause between two: it is a free service.
fn ask(path: &str, wanted: &dyn Fn() -> bool) -> Result<(u32, Vec<u8>), String> {
    static LAST: Mutex<Option<Instant>> = Mutex::new(None);
    let mut last = LAST.lock().unwrap_or_else(|e| e.into_inner());
    // Whoever skips through songs doesn't want the words of each.
    let pause = last.map_or(Duration::ZERO, |l| Duration::from_millis(300).saturating_sub(l.elapsed()));
    std::thread::sleep(pause.max(Duration::from_millis(150)));
    if !wanted() {
        return Err("not wanted any more".into());
    }
    let said = crate::web::get("lrclib.net", path, 2 << 20);
    *last = Some(Instant::now());
    said
}

#[cfg(test)]
mod tests {
    use super::*;

    fn lines(text: &str) -> Vec<(f64, String)> {
        parse(text, 200.0).map(|s| s.lines.into_iter().map(|l| ((l.at * 100.0).round() / 100.0, l.text)).collect()).unwrap_or_default()
    }

    #[test]
    fn words_with_their_times() {
        let text = "\u{feff}[ar:Somebody]\r\n[offset:+500]\r\n[00:12.00]One\r\n  [00:14,5] Two\r\n[00:30.00] [01:45.000]Again\r\n[00:20]\r\n[00:20] [Chorus] three < four\r\n[00:40.00]<00:40.10>Word <00:40.60> by <00:41.00>word\r\nnot timed\r\n";
        let found = lines(text);
        let expected = [(11.5, "One"), (14.0, "Two"), (19.5, ""), (19.5, "[Chorus] three < four"), (29.5, "Again"), (39.5, "Word by word"), (104.5, "Again")];
        assert_eq!(found, expected.map(|(at, t)| (at, t.to_string())));
        // The old way with a colon before the parts of a second; and an hour of talk.
        assert_eq!(lines("[00:12:50]a\n[02:01:5]b"), [(12.5, "a".into()), (121.5, "b".into())]);
        let talk = parse("[00:12:50]a\n[01:01:05]b", 4000.0).unwrap();
        assert_eq!(talk.lines.iter().map(|l| l.at).collect::<Vec<_>>(), [770.0, 3665.0]);
    }

    #[test]
    fn words_without_times() {
        let sheet = parse("\n[ti:X]\n\nFirst\n\n\nSecond [live]\n[Chorus]\n\n", 200.0).unwrap();
        assert!(!sheet.timed);
        assert_eq!(sheet.lines.iter().map(|l| l.text.as_str()).collect::<Vec<_>>(), ["First", "", "Second [live]", "[Chorus]"]);
        assert!(parse("", 1.0).is_none() && parse("[ar:x]\n[00:01.00]\n \n", 1.0).is_none() && parse("[[[]]]<<<>:::[:]", 0.0).is_some());
        for bad in ["[99999999999999999999:00]x", "[1:2:3:4]x", "[-1:00]x", "[1:-5]x", "[a:b]x", "[:]x", "[1:99:1]x"] {
            assert!(!parse(bad, 0.0).is_some_and(|s| s.timed), "{bad}");
        }
    }

    #[test]
    fn what_is_kept_is_found_again() {
        let folder = std::env::temp_dir().join(format!("mixtape-words-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&folder);
        let kept = Kept { here: folder.join("here"), other: Some(folder.join("other")) };
        let mut song = Track::named("Title", "Artist", "Album");
        song.seconds = 200.0;
        song.path = folder.join("song.mp3");
        let never = || panic!("the internet is not to be asked");
        let find = |kept: &Kept| match super::find(&song, kept, false, false, &never) {
            Answer::Found(s) => s.lines[0].text.clone(),
            other => format!("{other:?}"),
        };
        // The name is the one that the other Mixtape gives it.
        assert_eq!(name(&song), hash("artist\u{1f}title\u{1f}200"));
        assert_eq!(find(&kept), "NotAsked");
        keep(&kept.here, &(name(&song) + ".lrc"), "#none 5");
        assert_eq!(find(&kept), "NotAsked"); // that was long ago
        let now = SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_secs();
        keep(&kept.here, &(name(&song) + ".lrc"), &format!("#none {now}"));
        assert_eq!(find(&kept), "Nothing");
        assert_eq!(super::find(&song, &kept, false, true, &never), Answer::NotAsked);
        keep(kept.other.as_ref().unwrap(), &(name(&song) + ".lrc"), "[00:01.00]the other's");
        assert_eq!(find(&kept), "the other's");
        std::fs::write(folder.join("song.lrc"), [0xff, 0xfe, b'b', 0, b'e', 0, b's', 0, 0x51, 0x01]).unwrap();
        assert_eq!(find(&kept), "beső");
        choose(&song, &kept, "chosen");
        assert_eq!(find(&kept), "chosen");
        std::fs::remove_dir_all(&folder).unwrap();
    }

    /// Asks the real one, for a song that everybody knows: `cargo test -- --ignored the_internet`.
    #[test]
    #[ignore]
    fn the_internet() {
        let folder = std::env::temp_dir().join(format!("mixtape-web-{}", std::process::id()));
        let kept = Kept { here: folder.clone(), other: None };
        let mut song = Track::named("Bohemian Rhapsody", "Queen", "A Night at the Opera");
        song.seconds = 355.0;
        song.path = folder.join("nowhere.mp3");
        let Answer::Found(sheet) = find(&song, &kept, true, false, &|| true) else { panic!("not found") };
        assert!(sheet.timed && sheet.lines.len() > 30);
        assert!(matches!(find(&song, &kept, false, false, &|| true), Answer::Found(s) if s == sheet));
        let others = others(&song).unwrap();
        assert!(!others.is_empty() && others[0].timed && (others[0].seconds - 355.0).abs() < 10.0);
        song.title = "No song has this name 8461".into();
        assert_eq!(find(&song, &kept, true, false, &|| true), Answer::Nothing);
        std::fs::remove_dir_all(&folder).unwrap();
    }
}
