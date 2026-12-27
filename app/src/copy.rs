//! Copying songs from this computer to an iPod, on threads of its own: what an iPod can't play becomes AAC on the way,
//! by ffmpeg.

use crate::change;
use crate::days;
use crate::ipod;
use crate::left::Left;
use crate::library::Track;
use crate::lyrics::Kept;
use crate::outside::program;
use crate::renew;
use crate::smart::{self, Smart};
use crate::words::{count, say, t};
use lofty::config::ParseOptions;
use lofty::file::{AudioFile, FileType, TaggedFileExt};
use lofty::mp4::{Mp4Codec, Mp4File};
use lofty::probe::Probe;
use lofty::tag::{Accessor, ItemKey};
use mixtape_player::guard::guarded;
use mixtape_core::Error;
use mixtape_core::artwork::Picture;
use mixtape_core::device::Device;
use mixtape_core::pictures::Size;
use mixtape_core::put::{self, Song, Writer};
use std::collections::{HashMap, HashSet};
use std::io::{BufRead, BufReader, ErrorKind, Read};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering::Relaxed};
use std::sync::Arc;
use std::sync::mpsc::{channel, sync_channel};
use std::thread::JoinHandle;
use std::time::Duration;

/// An iPod's songs are made with so many bits a second.
const KBPS: u64 = 256;
/// So much stays free on the iPod, for its list and what it writes itself.
pub const SPARE: u64 = 20_000_000;

/// What is to be on the iPod.
#[derive(Clone, Debug, Default)]
pub struct Order {
    pub songs: Vec<Arc<Track>>,
    pub lists: Vec<Wanted>,
    /// Those that are there get what goes by their rules of the new songs.
    pub smarts: Vec<Smart>,
    /// Where the words of songs are kept, if they get them along.
    pub words: Option<Kept>,
}

/// A playlist of this computer that is to be there as well.
#[derive(Clone, Debug, PartialEq)]
pub struct Wanted {
    pub name: String,
    /// The playlist there that becomes this one, and how many songs of it, which are only there, stay in it.
    pub known: Option<u64>,
    pub stay: usize,
    pub songs: Vec<Piece>,
}

/// One song of it.
#[derive(Clone, Debug, PartialEq)]
pub enum Piece {
    /// Copied now, from here.
    New(PathBuf),
    /// On the iPod already: how it is listed there.
    There(Arc<Track>),
}

/// What goes from one place to the other.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Kind {
    #[default]
    Songs,
    Films,
    Photos,
    /// For songs that are there already.
    Covers,
    Words,
}

impl Kind {
    pub fn count(self, n: usize) -> String {
        count(n, match self {
            Kind::Songs | Kind::Covers | Kind::Words => "song",
            Kind::Films => "video",
            Kind::Photos => "photo",
        })
    }
}

pub enum Told {
    /// There are so many, as it has turned out.
    Of(usize),
    /// This one is on its way; so many are done.
    At(usize, String),
    /// So much of it is done, up to 1.
    Part(f32),
    Done(Outcome),
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Outcome {
    pub kind: Kind,
    pub copied: usize,
    /// So many were there, the very same; and, to this computer, which file each song of the iPod is now.
    pub there: usize,
    /// So many get nothing, because there is nothing for them.
    pub without: usize,
    /// Why the songs have no covers, although the iPod shows some.
    pub no_covers: Option<String>,
    pub made: HashMap<PathBuf, PathBuf>,
    /// The playlists that are there now; and those that aren't as they should be, because it ended before its time.
    pub lists: Vec<String>,
    pub unfinished: Vec<String>,
    /// Those that couldn't be copied, and why.
    pub failed: Vec<(String, String)>,
    pub stopped: bool,
    /// Why it ended before its time, or why nothing was kept.
    pub trouble: Option<String>,
}

/// One that is running.
pub struct Copying {
    stop: Arc<AtomicBool>,
    thread: Option<JoinHandle<()>>,
}

impl Copying {
    /// `data` is where it is remembered what was copied, until the iPod's list is written.
    pub fn start(root: PathBuf, order: Order, ffmpeg: Option<PathBuf>, data: PathBuf, tell: impl Fn(Told) + Send + 'static) -> Copying {
        let copy = move |stop: &AtomicBool, tell: &dyn Fn(Told)| {
            let outcome = copy(&root, &order, ffmpeg.as_deref(), &data, stop, tell);
            let _ = ipod::settle(&root);
            outcome
        };
        Copying::run(copy, tell)
    }

    /// Whatever is copied, and wherever to.
    pub fn run(copy: impl FnOnce(&AtomicBool, &dyn Fn(Told)) -> Outcome + Send + 'static, tell: impl Fn(Told) + Send + 'static) -> Copying {
        let stop = Arc::new(AtomicBool::new(false));
        let stopped = stop.clone();
        let run = move || {
            let outcome = copy(&stopped, &tell);
            tell(Told::Done(outcome));
        };
        Copying { stop, thread: Some(std::thread::Builder::new().name("copying".into()).spawn(run).expect("a thread")) }
    }

    /// No more songs; those that are there by now are kept.
    pub fn stop(&self) {
        self.stop.store(true, Relaxed);
    }
}

impl Drop for Copying {
    /// The iPod's list is written at the end: never leave before that.
    fn drop(&mut self) {
        self.stop();
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}

/// Can an iPod play a file of this kind? Of an .m4a the inside decides, see [`fits`].
pub fn is_known(path: &Path) -> bool {
    path.extension().and_then(|e| e.to_str()).is_some_and(|e| ["mp3", "m4a", "m4b", "wav", "aif", "aiff"].iter().any(|k| e.eq_ignore_ascii_case(k)))
}

/// About so many bytes will it be there.
pub fn size(track: &Track) -> u64 {
    if is_known(&track.path) { track.size() } else { (track.seconds * (KBPS * 1000 / 8) as f64 * 1.03) as u64 + 50_000 }
}

/// Where it was said to be when the program began, for those that nobody can tell.
#[cfg(not(windows))]
pub static CHOSEN: std::sync::OnceLock<PathBuf> = std::sync::OnceLock::new();

/// Where ffmpeg is: where it was said to be, beside this program, on the PATH, or where winget puts it.
pub fn ffmpeg(chosen: Option<&Path>) -> Option<PathBuf> {
    if let Some(file) = chosen.filter(|f| f.is_file()) {
        return Some(file.into());
    }
    let beside = std::env::current_exe().ok().and_then(|e| Some(e.parent()?.to_path_buf()));
    let path = std::env::var_os("PATH").map(|p| std::env::split_paths(&p).collect::<Vec<_>>()).unwrap_or_default();
    let winget = std::env::var_os("LOCALAPPDATA").map(|l| PathBuf::from(l).join("Microsoft/WinGet/Links"));
    beside.into_iter().chain(path).chain(winget).filter(|f| f.is_absolute()).map(|f| f.join(if cfg!(windows) { "ffmpeg.exe" } else { "ffmpeg" })).find(|f| f.is_file())
}

/// Deleted when it is not needed any more.
pub struct Temp(pub PathBuf);

impl Drop for Temp {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.0);
    }
}

fn copy(root: &Path, order: &Order, ffmpeg: Option<&Path>, data: &Path, stop: &AtomicBool, tell: &dyn Fn(Told)) -> Outcome {
    let songs = &order.songs;
    let mut outcome = Outcome::default();
    let mut writer = match open(root) {
        Ok(writer) => writer,
        Err(why) => return Outcome { trouble: Some(why), ..outcome },
    };
    let mut left = Left::clean(data, &writer);
    // The numbers they got there, by their files here.
    let mut new: HashMap<&Path, u32> = HashMap::new();
    let temp = aside("songs");
    let _ = std::fs::create_dir_all(&temp);
    let go_on = || !stop.load(Relaxed);
    let next = AtomicUsize::new(0);
    // Three are made ready at the same time, and only a few wait: the iPod is the slow one.
    let (ready, come) = sync_channel(1);
    let sizes = writer.cover_sizes();
    let words = order.words.as_ref().filter(|_| writer.device().generation.shows_words());
    std::thread::scope(|s| {
        for _ in 0..3.min(songs.len()) {
            let (ready, next, temp, sizes) = (ready.clone(), &next, &temp, &sizes);
            s.spawn(move || {
                while go_on() {
                    let i = next.fetch_add(1, Relaxed);
                    let Some(track) = songs.get(i) else { break };
                    let made = prepare(track, ffmpeg, &temp.join(format!("{i}.m4a")), &go_on).map(|ready| ready.with(track, sizes, words, &temp.join(format!("{i}-"))));
                    if ready.send((track, made)).is_err() {
                        break;
                    }
                }
            });
        }
        drop(ready);
        let come = come; // gone at the end of this block, or a thread would wait for ever to hand over its song
        while let Ok((track, made)) = come.recv() {
            if !go_on() {
                break;
            }
            tell(Told::At(outcome.copied + outcome.failed.len(), track.title.clone()));
            let added = made.and_then(|Ready { file, song, cover, temp: _temp }| {
                let size = std::fs::metadata(&file).map_or(0, |m| m.len()) + renew::room(&sizes);
                if ipod::space(root).is_some_and(|(free, _)| free < size + SPARE) {
                    outcome.trouble = Some(t("The iPod is full").into());
                    return Err(String::new());
                }
                let added = writer.add(&file, &song, &go_on, &mut |placed| left.add([placed])).inspect(|id| {
                    // If that can't be done, it is a song without one.
                    if let Some(cover) = cover {
                        let _ = writer.set_cover(*id, &cover);
                    }
                });
                added.map_err(|e| {
                    if !root.join("iPod_Control").is_dir() {
                        outcome.trouble = Some(t("The iPod was disconnected").into());
                    } else if matches!(&e, Error::Io(e) if e.kind() == ErrorKind::StorageFull) {
                        outcome.trouble = Some(t("The iPod is full").into());
                    }
                    e.to_string()
                })
            });
            match added {
                Ok(id) => {
                    new.insert(&track.path, id);
                    outcome.copied += 1;
                }
                Err(_) if !go_on() || outcome.trouble.is_some() => break,
                Err(why) => outcome.failed.push((track.title.clone(), why)),
            }
        }
        outcome.stopped = !go_on();
        stop.store(true, Relaxed);
    });
    let _ = std::fs::remove_dir(&temp);
    let mut is_sure = true;
    if outcome.copied > 0 || !outcome.stopped && outcome.trouble.is_none() && !order.lists.is_empty() {
        tell(Told::At(outcome.copied + outcome.failed.len(), String::new()));
        make_lists(&mut writer, &order.lists, &new, &mut outcome);
        smart::refresh(&mut writer, &order.smarts, days::now());
        let saved = writer.save().map(|saved| outcome.no_covers = saved.no_covers.filter(|_| outcome.copied > 0));
        if let Err(why) = saved {
            (outcome.copied, outcome.lists, outcome.unfinished) = (0, vec![], vec![]);
            // That one says where a good list is: it must be heard.
            let is_said = root.join("iPod_Control").is_dir() || matches!(why, Error::NotRestored(_));
            outcome.trouble = Some(if is_said { why.to_string() } else { t("The iPod was disconnected before its song list was written").into() });
            is_sure = false;
        }
    }
    // Listed now, or taken back. If that isn't sure, the next time shows it.
    if is_sure && root.join("iPod_Control").is_dir() {
        left.settle();
    }
    outcome
}

/// The playlists, with those of their songs that are there now. Songs that couldn't be copied are left out. If it was
/// stopped before all of them came, a playlist that was there stays as it was: next time it becomes the new one.
fn make_lists(writer: &mut Writer, lists: &[Wanted], new: &HashMap<&Path, u32>, outcome: &mut Outcome) {
    let library = writer.library().unwrap_or_default();
    let find = change::finder(&library);
    for list in lists {
        let known = library.playlists.iter().find(|p| Some(p.pid) == list.known && p.pid != 0 && !p.is_master && !p.is_smart && !p.is_podcast);
        let ended = outcome.stopped || outcome.trouble.is_some();
        let is_whole = !ended || list.songs.iter().all(|s| !matches!(s, Piece::New(path) if !new.contains_key(path.as_path())));
        if !is_whole && known.is_some() {
            outcome.unfinished.push(list.name.clone());
            continue;
        }
        // A song that is there may be in it several times.
        let songs = list.songs.iter().filter_map(|s| match s {
            Piece::New(path) => Some((new.get(path.as_path()).copied()?, true)),
            Piece::There(track) => Some((find(track)?, false)),
        });
        // Videos aren't shown here, so nobody knew that they are in it.
        let videos = known.iter().flat_map(|p| &p.tracks).copied().filter(|id| library.tracks.iter().any(|t| t.id == *id && t.is_video())).map(|id| (id, true));
        let mut seen = HashSet::new();
        let ids: Vec<u32> = songs.chain(videos).filter(|(id, once)| seen.insert(*id) || !once).map(|s| s.0).collect();
        if ids.is_empty() {
            continue;
        }
        let db = writer.database();
        let done = match known {
            Some(p) => Ok(p.pid),
            None => db.create_playlist(&list.name),
        };
        match done {
            Ok(pid) => {
                db.set_playlist(pid, &ids);
                if is_whole { &mut outcome.lists } else { &mut outcome.unfinished }.push(list.name.clone());
            }
            Err(why) => outcome.failed.push((list.name.clone(), why.to_string())),
        }
    }
}

/// The iPod there, to be written to: the only way to it.
pub fn open(root: &Path) -> Result<Writer, String> {
    if !ipod::may_write(root) {
        return Err(t("This is a test: a real iPod is only read").into());
    }
    let device = Device::find(root, ipod::space(root).map_or(0, |s| s.1)).ok_or(t("The iPod isn't there"))?;
    Writer::open(device).map_err(|e| e.to_string())
}

/// The file that is to be copied, what the iPod is told of it, its cover, and the file to delete afterwards.
struct Ready {
    file: PathBuf,
    song: Song,
    cover: Option<Vec<Picture>>,
    temp: Option<Temp>,
}

impl Ready {
    /// With its cover in these sizes, and with its words if it hasn't any itself.
    fn with(mut self, track: &Track, sizes: &[Size], words: Option<&Kept>, to: &Path) -> Ready {
        self.cover = renew::picture(track, sizes);
        if !self.song.has_lyrics && let Some(made) = words.and_then(|kept| renew::copy_with_words(track, &self.file, kept, to.into())) {
            (self.song.has_lyrics, self.file, self.temp) = (true, made.0.clone(), Some(made));
        }
        self
    }
}

fn prepare(track: &Track, ffmpeg: Option<&Path>, temp: &Path, go_on: &dyn Fn() -> bool) -> Result<Ready, String> {
    let mut song = Song { title: track.title.clone(), artist: track.artist.clone(), album: track.album.clone(), album_artist: track.album_artist.clone(), length_ms: (track.seconds * 1000.0) as u32, ..Song::default() };
    if !track.path.is_file() {
        return Err(t("the file is not there").into());
    }
    tags(&track.path, &mut song);
    if is_known(&track.path) && fits(&track.path, &mut song) {
        return Ok(Ready { file: track.path.clone(), song, cover: None, temp: None });
    }
    let ffmpeg = ffmpeg.ok_or(t("it has to be converted, and ffmpeg isn't there"))?;
    let made = Temp(temp.to_path_buf());
    // With its picture, a small one; or without, if that is what doesn't work.
    convert(ffmpeg, &track.path, temp, true, go_on).or_else(|why| if go_on() { convert(ffmpeg, &track.path, temp, false, go_on) } else { Err(why) })?;
    let asked = song.length_ms;
    if !fits(temp, &mut song) || song.length_ms == 0 {
        return Err(t("there is no sound in it that could be converted").into());
    }
    // It can end early without a word: a damaged file does that.
    if asked > 0 && song.length_ms.abs_diff(asked) > 3000 {
        return Err(say!("only {} of {} seconds could be converted", song.length_ms / 1000, asked / 1000));
    }
    Ok(Ready { file: temp.to_path_buf(), song, cover: None, temp: Some(made) })
}

/// What the list of songs in the window doesn't know, but the iPod wants to.
fn tags(path: &Path, song: &mut Song) {
    if crate::wma::is_wma(path) {
        let w = crate::wma::tags(path).unwrap_or_default();
        (song.genre, song.composer, song.year) = (w.genre, w.composer, w.year);
        ((song.track_number, song.total_tracks), (song.disc_number, song.total_discs)) = (w.track, w.disc);
        return;
    }
    let options = ParseOptions::new().read_cover_art(false);
    let Some(Ok(file)) = guarded(|| Probe::open(path).map(|p| p.options(options)).and_then(|p| p.read())) else { return };
    let Some(tag) = file.primary_tag().or(file.first_tag()) else { return };
    song.genre = tag.genre().unwrap_or_default().trim().into();
    song.composer = tag.get_string(ItemKey::Composer).unwrap_or_default().trim().into();
    song.year = tag.date().map_or(0, |d| d.year as u32);
    (song.track_number, song.total_tracks) = (tag.track().unwrap_or(0), tag.track_total().unwrap_or(0));
    (song.disc_number, song.total_discs) = (tag.disk().unwrap_or(0), tag.disk_total().unwrap_or(0));
}

/// Can an iPod play this very file? If so, what kind it is, how long, and the like.
fn fits(path: &Path, song: &mut Song) -> bool {
    let options = || ParseOptions::new().read_cover_art(false);
    let Some(Ok(file)) = guarded(|| Probe::open(path).and_then(|p| Ok(p.guess_file_type()?)).map(|p| p.options(options())).and_then(|p| p.read())) else { return false };
    let p = file.properties();
    song.kind = match file.file_type() {
        FileType::Mpeg => put::MP3,
        FileType::Wav => put::WAV,
        FileType::Aiff => put::AIFF,
        FileType::Mp4 => {
            let inside = guarded(|| std::fs::File::open(path).ok().and_then(|mut f| Mp4File::read_from(&mut f, options()).ok())).flatten();
            match inside.filter(|f| !f.properties().is_drm_protected()).and_then(|f| f.properties().codec()) {
                Some(Mp4Codec::AAC) => put::AAC,
                Some(Mp4Codec::ALAC) => put::LOSSLESS,
                _ => return false,
            }
        }
        _ => return false,
    };
    song.length_ms = p.duration().as_millis() as u32;
    song.sample_rate = p.sample_rate().unwrap_or(0);
    song.bitrate = p.audio_bitrate().or(p.overall_bitrate()).unwrap_or(0);
    song.has_lyrics = file.primary_tag().or(file.first_tag()).is_some_and(|t| [ItemKey::Lyrics, ItemKey::UnsyncLyrics].into_iter().any(|k| t.get_string(k).is_some_and(|l| !l.trim().is_empty())));
    // More than a CD has is too much for them: they stay silent, or stop.
    let plain = song.kind == put::MP3 || song.kind == put::AAC || p.bit_depth().unwrap_or(16) == 16;
    (1..=48_000).contains(&song.sample_rate) && p.channels().unwrap_or(2) <= 2 && plain
}

fn convert(ffmpeg: &Path, from: &Path, to: &Path, picture: bool, go_on: &dyn Fn() -> bool) -> Result<(), String> {
    let mut command = program(ffmpeg);
    command.args(["-nostdin", "-v", "error", "-y", "-i"]).arg(from).args(["-map", "0:a:0"]);
    if picture {
        command.args(["-map", "0:v:0?", "-c:v", "mjpeg", "-q:v", "3", "-pix_fmt", "yuvj420p", "-vf", "scale=w='min(600,iw)':h=-2", "-disposition:v:0", "attached_pic"]);
    }
    command.args(["-c:a", "aac", "-profile:a", "aac_low", "-b:a"]).arg(format!("{KBPS}k")).args(["-ar", "44100", "-ac", "2", "-movflags", "+faststart", "-f", "ipod"]).arg(to);
    let (ok, said) = listen(&mut command, go_on, &|_| {})?;
    match () {
        () if ok => Ok(()),
        () if said.contains("No space left") => Err(t("there is no room on this computer to convert it").into()),
        () => Err(t("it can't be converted, the file may be damaged").into()),
    }
}

/// A folder for what is made before it goes to the iPod. Each kind has its own, as it is deleted in the end.
pub fn aside(what: &str) -> PathBuf {
    std::env::temp_dir().join(format!("mixtape-rust-{what}-{}", std::process::id()))
}

/// Lets ffmpeg run. Whether it went well, and what it said; `line` hears each line of its answers meanwhile.
pub fn listen(command: &mut Command, go_on: &dyn Fn() -> bool, line: &dyn Fn(&str)) -> Result<(bool, String), String> {
    #[cfg(windows)]
    std::os::windows::process::CommandExt::creation_flags(command, 0x0800_0000 | 0x4000); // no console, and the rest goes first
    let mut child = command.stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::piped()).spawn().map_err(|e| say!("ffmpeg can't be started: {}", e))?;
    let (mut errors, answers) = (child.stderr.take().expect("asked for"), child.stdout.take().expect("asked for"));
    let said = std::thread::spawn(move || {
        let mut all = vec![];
        let _ = errors.read_to_end(&mut all);
        String::from_utf8_lossy(&all).into_owned()
    });
    let (tell, hear) = channel();
    std::thread::spawn(move || BufReader::new(answers).lines().map_while(Result::ok).all(|l| tell.send(l).is_ok()));
    let status = loop {
        hear.try_iter().for_each(|l| line(&l));
        if !go_on() {
            let _ = child.kill();
            let _ = child.wait();
            return Err("stopped".into());
        }
        match child.try_wait() {
            Ok(Some(status)) => break status,
            Ok(None) => std::thread::sleep(Duration::from_millis(20)),
            Err(e) => return Err(e.to_string()),
        }
    };
    Ok((status.success(), said.join().unwrap_or_default()))
}

#[cfg(test)]
pub mod tests {
    use super::*;
    use mixtape_core::read::Library;

    /// ffmpeg with a console of its own that isn't seen: if the one of the tests goes away, it goes on.
    pub fn quiet(ffmpeg: &Path) -> Command {
        #[cfg_attr(not(windows), allow(unused_mut))]
        let mut command = Command::new(ffmpeg);
        #[cfg(windows)]
        std::os::windows::process::CommandExt::creation_flags(&mut command, 0x0800_0000);
        command
    }

    /// An iPod's database without a song.
    pub fn empty_list() -> Vec<u8> {
        let chunk = |tag: &[u8; 4], header: usize, set: &[(usize, u8)], inside: &[u8], whole: bool| {
            let mut b = vec![0u8; header];
            b[..4].copy_from_slice(tag);
            b[4] = header as u8;
            set.iter().for_each(|(at, v)| b[*at] = *v);
            b.extend(inside);
            if whole {
                let len = b.len() as u32;
                b[8..12].copy_from_slice(&len.to_le_bytes());
            }
            b
        };
        let set = |kind: u8, inside: Vec<u8>| chunk(b"mhsd", 0x60, &[(0x0C, kind)], &inside, true);
        let songs = set(1, chunk(b"mhlt", 0x5C, &[], &[], false));
        let master = chunk(b"mhyp", 0x6C, &[(0x14, 1), (0x1C, 9)], &[], true);
        let lists = |kind| set(kind, chunk(b"mhlp", 0x5C, &[(8, 1)], &master, false));
        chunk(b"mhbd", 0xBC, &[(0x10, 0x13), (0x14, 3)], &[songs, lists(2), lists(3)].concat(), true)
    }

    /// A second of a tone, as a .wav.
    pub fn wav(path: &Path, rate: u32, channels: u16) {
        let frames = (0..rate).flat_map(|i| std::iter::repeat_n(((i as f32 * 0.06).sin() * 9000.0) as i16, channels as usize)).flat_map(i16::to_le_bytes);
        let sound: Vec<u8> = frames.collect();
        let mut b = b"RIFF".to_vec();
        b.extend((sound.len() as u32 + 36).to_le_bytes());
        b.extend(b"WAVEfmt \x10\0\0\0\x01\0");
        b.extend(channels.to_le_bytes());
        b.extend(rate.to_le_bytes());
        b.extend((rate * channels as u32 * 2).to_le_bytes());
        b.extend((channels * 2).to_le_bytes());
        b.extend(b"\x10\0data");
        b.extend((sound.len() as u32).to_le_bytes());
        b.extend(sound);
        std::fs::write(path, b).unwrap();
    }

    #[test]
    fn copies_what_it_can_and_says_what_it_cannot() {
        let folder = std::env::temp_dir().join(format!("mixtape-copy-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&folder);
        let root = folder.join("ipod");
        for f in ["Device", "iTunes", "Music/F00"] {
            std::fs::create_dir_all(root.join("iPod_Control").join(f)).unwrap();
        }
        std::fs::write(root.join("iPod_Control/Device/SysInfo"), "ModelNumStr: M9807\n").unwrap();
        let list = root.join("iPod_Control/iTunes/iTunesDB");
        let song = |name: &str| {
            let mut t = Track::named(name, "Artist", "Album");
            (t.path, t.seconds) = (folder.join(name), 1.0);
            Arc::new(t)
        };
        wav(&folder.join("cd.wav"), 44100, 2);
        wav(&folder.join("studio.wav"), 96000, 2);
        std::fs::write(folder.join("bad.wav"), "no sound").unwrap();
        let songs = [song("cd.wav"), song("bad.wav"), song("none.flac"), song("studio.wav")];
        let go = |songs: &[Arc<Track>], ffmpeg: Option<&Path>, stop: bool| copy(&root, &Order { songs: songs.to_vec(), lists: vec![], smarts: vec![], words: None }, ffmpeg, &folder, &AtomicBool::new(stop), &|_| {});
        // Without a list there is nothing to add to.
        assert!(go(&songs, None, false).trouble.is_some());
        std::fs::write(&list, empty_list()).unwrap();
        let before = std::fs::read(&list).unwrap();
        assert_eq!(go(&songs, None, true), Outcome { stopped: true, ..Outcome::default() });
        assert_eq!(std::fs::read(&list).unwrap(), before);

        let without = go(&songs, None, false);
        assert_eq!((without.copied, without.failed.len(), without.trouble), (1, 3, None));
        let read = || Library::read(&std::fs::read(&list).unwrap()).unwrap();
        assert_eq!(read().tracks.len(), 1);
        if let Some(ffmpeg) = ffmpeg(None) {
            let with = go(&songs, Some(&ffmpeg), false);
            assert_eq!((with.copied, with.failed.len()), (2, 2), "{:?}", with.failed);
            let now = read();
            let made = now.tracks.iter().find(|t| t.title.as_deref() == Some("studio.wav")).unwrap();
            assert_eq!((made.sample_rate, made.file_type.as_deref()), (44100, Some(put::AAC)));
            assert!(made.length_ms.abs_diff(1000) < 80 && made.location.as_deref().unwrap().ends_with(".m4a"));
        }
        // What was left from a time it was pulled out goes, and so does the note about it.
        let (left, note) = (root.join("iPod_Control/Music/F00/ipcmleft.mp3"), folder.join("unfinished.json"));
        assert!(!note.exists());
        std::fs::write(&left, "abc").unwrap();
        std::fs::write(&note, r#"{"9":[[":iPod_Control:Music:F00:ipcmleft.mp3",3]],"5":[[":iPod_Control:Music:F00:ipcmleft.mp3",3]]}"#).unwrap();
        go(&songs[..1], None, false);
        // That of another iPod waits for that one.
        assert_eq!((left.exists(), std::fs::read_to_string(&note).unwrap().as_str()), (false, r#"{"5":[[":iPod_Control:Music:F00:ipcmleft.mp3",3]]}"#));
        std::fs::remove_file(&note).unwrap();

        // Playlists: with what was copied now and what was there; what couldn't be copied is left out.
        let there = ipod::look(&root, &folder).unwrap().songs;
        let wanted = |name: &str, known, songs| Wanted { name: name.into(), known, stay: 0, songs };
        let new = |i: usize| Piece::New(songs[i].path.clone());
        let old = Piece::There(there[0].clone());
        let order = |lists| Order { songs: songs[..2].to_vec(), lists, smarts: vec![], words: None };
        let make = |order: &Order, stop: bool| copy(&root, order, None, &folder, &AtomicBool::new(stop), &|_| {});
        let before = std::fs::read(&list).unwrap();
        let both = order(vec![wanted("Új", None, vec![new(0), new(1), old.clone(), new(0)]), wanted("Semmi", None, vec![new(1)])]);
        assert_eq!((make(&both, true).lists.len(), std::fs::read(&list).unwrap() == before), (0, true));
        let made = make(&both, false);
        assert_eq!((made.copied, made.lists, made.failed.len()), (1, vec!["Új".to_string()], 1));
        let lists = || read().playlists.into_iter().filter(|p| !p.is_master).map(|p| (p.pid, p.name, p.tracks)).collect::<Vec<_>>();
        let last = read().tracks.last().unwrap().id;
        let first = lists().remove(0);
        assert_eq!((first.1.as_str(), &first.2), ("Új", &vec![last, there[0].id]));
        // The one that is there becomes the new one; without a song to copy as well.
        let again = Order { songs: vec![], lists: vec![wanted("Új", Some(first.0), vec![old.clone()]), wanted("Új", Some(12345), vec![old.clone(), old])], smarts: vec![], words: None };
        assert_eq!(make(&again, false), Outcome { lists: vec!["Új".into(); 2], ..Outcome::default() });
        assert_eq!(lists().iter().map(|l| (l.0 == first.0, l.2.clone())).collect::<Vec<_>>(), [(true, vec![there[0].id]), (false, vec![there[0].id; 2])]);
        // Stopped after the first: one that is there stays as it was, a new one is begun; and the next time both are whole.
        songs[..3].iter().for_each(|s| wav(&s.path, 44100, 1));
        let more = Order { songs: songs[..3].to_vec(), lists: vec![wanted("Új", Some(first.0), vec![new(1), new(0)]), wanted("Kezdett", None, vec![new(0), new(1), new(2)])], smarts: vec![], words: None };
        let stop = AtomicBool::new(false);
        // Any of them can be ready first, and the one that can't be copied counts as well.
        let begun = std::cell::Cell::new(0);
        let made = copy(&root, &more, None, &folder, &stop, &|t| if let Told::At(_, title) = t && !title.is_empty() && title != songs[2].title {
            begun.set(begun.get() + 1);
            stop.fetch_or(begun.get() == 2, Relaxed);
        });
        assert_eq!((made.copied, made.stopped, made.lists, made.unfinished), (1, true, vec![], vec!["Új".to_string(), "Kezdett".into()]));
        assert_eq!(lists().iter().map(|l| l.2.len()).collect::<Vec<_>>(), [1, 2, 1]);
        assert_eq!(lists()[0].2, [there[0].id]);
        let made = make(&more, false);
        assert_eq!((made.copied, made.failed.len(), made.lists.len(), made.unfinished.len(), lists()[0].2.len()), (2, 1, 2, 0, 2)); // a .flac needs ffmpeg
        assert!(!note.exists());
        assert!(!aside("songs").exists());
        std::fs::remove_dir_all(&folder).unwrap();
    }

    #[test]
    fn a_real_ipod_is_never_written_by_a_test() {
        assert!(ipod::may_write(&std::env::temp_dir()));
        #[cfg(windows)]
        assert!(!ipod::may_write(Path::new("C:\\")) && open(Path::new("C:\\")).is_err_and(|e| e.contains("test")));
    }
}
