//! Videos onto an iPod: those it can show go there as they are, the others are made small on the way, by ffmpeg.

use crate::album;
use crate::copy::{self, Kind, Outcome, SPARE, Temp, Told};
use crate::ipod;
use crate::left::Left;
use crate::library::fold;
use crate::words::{say, t};
use mixtape_core::Error;
use mixtape_core::film;
use mixtape_core::put::{FILM, Song};
use std::cell::Cell;
use std::collections::HashSet;
use std::io::ErrorKind;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};

pub const ENDINGS: [&str; 10] = ["mp4", "m4v", "mov", "avi", "mkv", "wmv", "flv", "webm", "mpg", "mpeg"];

pub fn is_film(path: &Path) -> bool {
    path.extension().and_then(|e| e.to_str()).is_some_and(|e| ENDINGS.iter().any(|k| e.eq_ignore_ascii_case(k)))
}

/// How large they are made: the picture, and thousands of bits a second for it, for its worst moments and for the sound.
struct Goal {
    size: (u32, u32),
    kbps: u32,
    most: u32,
    sound: u32,
    /// One that is ready may have so many altogether.
    ready: u64,
}

/// The first iPod that shows videos does 320 by 240 best; those after it can do more.
fn goal(sharp: bool) -> Goal {
    match sharp {
        false => Goal { size: (320, 240), kbps: 700, most: 768, sound: 128, ready: 1700 },
        true => Goal { size: (640, 480), kbps: 1400, most: 1500, sound: 160, ready: 2700 },
    }
}

/// What ffmpeg says of a file: how long it is, and whether there is a picture and sound in it.
#[derive(Debug, Default, PartialEq)]
struct Inside {
    seconds: f64,
    picture: bool,
    sound: bool,
}

fn inside(said: &str) -> Inside {
    let mut all = Inside::default();
    for line in said.lines().map(str::trim_start) {
        if let Some(time) = line.strip_prefix("Duration: ").and_then(|l| l.split(',').next()) {
            let parts: Vec<f64> = time.split(':').filter_map(|p| p.trim().parse().ok()).collect();
            if let [h, m, s] = parts[..] {
                all.seconds = h * 3600.0 + m * 60.0 + s;
            }
        } else if line.starts_with("Stream #") {
            all.picture |= line.contains(": Video: ") && !line.contains("(attached pic)");
            all.sound |= line.contains(": Audio: ");
        }
    }
    all
}

/// The file to copy, how long it is, how many bits a second, of what rate its sound; and what to delete afterwards.
struct Ready {
    file: PathBuf,
    film: film::Film,
    bytes: u64,
    _temp: Option<Temp>,
}

fn prepare(path: &Path, goal: &Goal, ffmpeg: Option<&Path>, temp: &Path, go_on: &dyn Fn() -> bool, part: &dyn Fn(f64)) -> Result<Ready, String> {
    let bytes = std::fs::metadata(path).map_err(|_| t("the file is not there"))?.len();
    let as_it_is = film::look(path);
    if let Some(film) = as_it_is.filter(|f| f.fits(goal.size, goal.ready, bytes)) {
        return Ok(Ready { file: path.into(), film, bytes, _temp: None });
    }
    let ffmpeg = ffmpeg.ok_or(t("it has to be converted, and ffmpeg isn't there"))?;
    let mut ask = Command::new(ffmpeg);
    ask.args(["-nostdin", "-hide_banner", "-i"]).arg(path);
    // Without anything to do it ends with an error; what is wanted is said before that.
    let Inside { seconds, picture, sound } = inside(&copy::listen(&mut ask, go_on, &|_| {})?.1);
    if !picture {
        return Err(t("there is no video in it, or it is damaged").into());
    }
    let made = Temp(temp.into());
    let mut command = Command::new(ffmpeg);
    command.args(["-nostdin", "-v", "error", "-progress", "pipe:1", "-y", "-i"]).arg(path);
    if !sound {
        // Some iPods don't show one without any.
        command.args(["-f", "lavfi", "-i", "anullsrc=r=48000:cl=stereo", "-shortest"]);
    }
    let (w, h) = goal.size;
    command.args(["-map", "0:V:0", "-map", if sound { "0:a:0" } else { "1:a:0" }, "-map_chapters", "-1", "-c:v", "libx264", "-profile:v", "baseline", "-level", "3.0"]);
    command.args(["-x264-params", "ref=1:bframes=0:cabac=0:weightp=0:8x8dct=0", "-pix_fmt", "yuv420p", "-r", "30", "-vf"]);
    command.arg(format!("scale='min({w},iw)':'min({h},ih)':force_original_aspect_ratio=decrease,pad={w}:{h}:(ow-iw)/2:(oh-ih)/2:black,setsar=1"));
    command.args(["-b:v", &format!("{}k", goal.kbps), "-maxrate", &format!("{}k", goal.most), "-bufsize", &format!("{}k", goal.most * 2)]);
    command.args(["-c:a", "aac", "-profile:a", "aac_low", "-b:a", &format!("{}k", goal.sound), "-ar", "48000", "-ac", "2", "-movflags", "+faststart", "-f", "mp4"]).arg(temp);
    let (ok, said) = copy::listen(&mut command, go_on, &|line| {
        // It says "us", and means it.
        if let Some(at) = line.strip_prefix("out_time_us=").and_then(|n| n.trim().parse::<f64>().ok()).filter(|_| seconds > 0.0) {
            part((at / 1e6 / seconds).clamp(0.0, 1.0));
        }
    })?;
    if !ok {
        return Err(if said.contains("No space left") { t("there is no room on this computer to convert it") } else { t("it can't be converted, the file may be damaged") }.into());
    }
    let bytes = std::fs::metadata(temp).map_or(0, |m| m.len());
    let film = film::look(temp).filter(|f| f.seconds > 0.0 && f.width > 0).ok_or(t("it can't be converted, the file may be damaged"))?;
    // It can end early without a word: a damaged file does that.
    if seconds > 0.0 && film.seconds < seconds * 0.98 - 3.0 {
        return Err(say!("only {} of {} seconds could be converted", film.seconds as u64, seconds as u64));
    }
    Ok(Ready { file: temp.into(), film, bytes, _temp: Some(made) })
}

/// These files, and all videos in these folders, onto the iPod there, one after the other.
pub fn add(root: &Path, paths: &[PathBuf], sharp: bool, ffmpeg: Option<&Path>, data: &Path, stop: &AtomicBool, tell: &dyn Fn(Told)) -> Outcome {
    let mut outcome = Outcome { kind: Kind::Films, ..Outcome::default() };
    let files = album::files(paths, is_film);
    if files.is_empty() {
        outcome.trouble = Some(t("There are no videos in it").into());
        return outcome;
    }
    tell(Told::Of(files.len()));
    let mut writer = match copy::open(root) {
        Ok(writer) => writer,
        Err(why) => return Outcome { trouble: Some(why), ..outcome },
    };
    let library = match writer.library() {
        Ok(library) => library,
        Err(why) => return Outcome { trouble: Some(why.to_string()), ..outcome },
    };
    let mut there: HashSet<String> = library.tracks.iter().filter(|t| t.is_video()).filter_map(|t| t.title.as_deref()).map(fold).collect();
    let sizes: HashSet<u64> = library.tracks.iter().filter(|t| t.is_video()).map(|t| t.file_size as u64).collect();
    let mut left = Left::clean(data, &writer);
    let temp = std::env::temp_dir().join(format!("mixtape-rust-{}", std::process::id()));
    let _ = std::fs::create_dir_all(&temp);
    let go_on = || !stop.load(Relaxed);
    let goal = goal(sharp);
    for (i, path) in files.iter().enumerate() {
        if !go_on() {
            break;
        }
        let title = path.file_stem().unwrap_or_default().to_string_lossy().trim().to_string();
        tell(Told::At(i, title.clone()));
        if there.contains(&fold(&title)) || std::fs::metadata(path).is_ok_and(|m| m.len() > 0 && sizes.contains(&m.len())) {
            outcome.there += 1;
            continue;
        }
        // Told as seldom as it can be seen.
        let last = Cell::new(0.0);
        let part = |to: f64| if to - last.get() >= 0.004 {
            last.set(to);
            tell(Told::Part(to as f32));
        };
        let ready = prepare(path, &goal, ffmpeg, &temp.join(format!("{i}.m4v")), &go_on, &|p| part(p * 0.9));
        let added = ready.and_then(|ready| {
            let (film, bytes) = (ready.film, ready.bytes);
            if ipod::space(root).is_some_and(|(free, _)| free < bytes + SPARE) {
                outcome.trouble = Some(t("The iPod is full").into());
                return Err(String::new());
            }
            let song = Song {
                title: title.clone(),
                kind: FILM,
                film: true,
                length_ms: (film.seconds * 1000.0) as u32,
                bitrate: (bytes as f64 * 8.0 / 1000.0 / film.seconds.max(1.0)) as u32,
                sample_rate: film.sound.map_or(0, |s| s.rate),
                ..Song::default()
            };
            // It asks this before each piece.
            let (from, asked) = (last.get(), Cell::new(0u64));
            let pieces = || {
                asked.set(asked.get() + 1);
                part(from + (1.0 - from) * (asked.get() as f64 * (1 << 18) as f64 / bytes.max(1) as f64).min(1.0));
                go_on()
            };
            writer.add(&ready.file, &song, &pieces, &mut |placed| left.add([placed])).map_err(|e| {
                if !root.join("iPod_Control").is_dir() {
                    outcome.trouble = Some(t("The iPod was disconnected").into());
                } else if matches!(&e, Error::Io(e) if e.kind() == ErrorKind::StorageFull) {
                    outcome.trouble = Some(t("The iPod is full").into());
                }
                e.to_string()
            })
        });
        match added {
            Ok(_) => {
                there.insert(fold(&title));
                outcome.copied += 1;
            }
            Err(_) if !go_on() || outcome.trouble.is_some() => break,
            Err(why) => outcome.failed.push((title, why)),
        }
    }
    outcome.stopped = !go_on();
    let _ = std::fs::remove_dir(&temp);
    let mut is_sure = true;
    if outcome.copied > 0 {
        tell(Told::At(files.len(), String::new()));
        if let Err(why) = writer.save() {
            outcome.copied = 0;
            let is_said = root.join("iPod_Control").is_dir() || matches!(why, Error::NotRestored(_));
            outcome.trouble = Some(if is_said { why.to_string() } else { t("The iPod was disconnected before its song list was written").into() });
            is_sure = false;
        }
    }
    if is_sure && root.join("iPod_Control").is_dir() {
        left.settle();
    }
    outcome
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_ffmpeg_says_of_a_file() {
        let said = "Input #0, matroska,webm, from 'x.mkv':\n  Duration: 01:02:03.50, start: 0.000000, bitrate: 512 kb/s\n  Stream #0:0: Video: mjpeg (Baseline), yuvj420p, 600x600 (attached pic)\n  Stream #0:1(hun): Audio: aac (LC), 48000 Hz, stereo, fltp (default)\nAt least one output file must be specified\n";
        assert_eq!(inside(said), Inside { seconds: 3723.5, picture: false, sound: true });
        assert_eq!(inside("  Duration: N/A, bitrate: N/A\n    Stream #0:0: Video: h264 (High), yuv420p, 640x360\n"), Inside { seconds: 0.0, picture: true, sound: false });
        assert_eq!(inside("x.txt: Invalid data found when processing input"), Inside::default());
        assert!(is_film(Path::new("a/B.MKV")) && !is_film(Path::new("mkv")) && !is_film(Path::new("a.mp3")));
    }

    /// To have some to look at: `MIXTAPE_TO` is a pretend iPod, `MIXTAPE_FROM` a folder.
    #[test]
    #[ignore = "it writes to the iPod it is told"]
    fn fill_an_ipod() {
        let [to, from] = ["MIXTAPE_TO", "MIXTAPE_FROM"].map(|name| PathBuf::from(std::env::var_os(name).unwrap()));
        let (stop, from) = (AtomicBool::new(false), [from]);
        println!("{:?}", album::add(&to, &from, &stop, &|_| {}));
        println!("{:?}", add(&to, &from, true, copy::ffmpeg(None).as_deref(), &to, &AtomicBool::new(false), &|_| {}));
    }

    /// With real files, made by ffmpeg itself, if it is there.
    #[test]
    fn videos_come_as_the_ipod_wants_them() {
        let Some(ffmpeg) = copy::ffmpeg(None) else { return };
        let root = album::tests::ipod("films");
        let (here, list) = (root.join("here"), root.join("iPod_Control/iTunes/iTunesDB"));
        std::fs::create_dir_all(&here).unwrap();
        std::fs::create_dir_all(list.parent().unwrap()).unwrap();
        std::fs::write(&list, copy::tests::empty_list()).unwrap();
        let make = |name: &str, args: &[&str]| {
            let done = Command::new(&ffmpeg).args(["-v", "error", "-y", "-f", "lavfi", "-i", "testsrc=s=800x450:r=25:d=2"]).args(args).arg(here.join(name)).status().unwrap();
            assert!(done.success(), "{name}");
        };
        make("Nyár.mkv", &["-f", "lavfi", "-i", "sine=d=2", "-c:v", "libx264", "-c:a", "libmp3lame"]);
        make("silent.avi", &["-c:v", "mpeg4"]);
        make("ready.mp4", &["-f", "lavfi", "-i", "sine=d=2", "-vf", "scale=320:180", "-c:v", "libx264", "-profile:v", "baseline", "-level", "3.0", "-pix_fmt", "yuv420p", "-c:a", "aac"]);
        std::fs::write(here.join("bad.mov"), "no video").unwrap();
        std::fs::write(here.join("notes.txt"), "no video").unwrap();
        let parts = std::cell::RefCell::new(vec![]);
        let go = |with: Option<&Path>, stop| add(&root, std::slice::from_ref(&here), true, with, &root, &AtomicBool::new(stop), &|told| if let Told::Part(p) = told { parts.borrow_mut().push(p) });
        assert!(go(None, true).stopped);
        let first = go(None, false);
        assert_eq!((first.copied, first.failed.len(), &first.trouble), (1, 3, &None), "{first:?}");
        let all = go(Some(&ffmpeg), false);
        assert_eq!((all.copied, all.there, all.failed.len(), &all.trouble), (2, 1, 1, &None), "{all:?}");
        assert_eq!(all.failed[0].0, "bad");
        assert!(parts.borrow().iter().all(|p| (0.0..=1.0).contains(p)) && !parts.borrow().is_empty());
        let there = ipod::look(&root, &root).unwrap();
        assert_eq!((there.songs.len(), there.videos.len(), there.shows_videos), (0, 3, true));
        for film in &there.videos {
            let is = film::look(&film.path).unwrap();
            assert!(is.fits((640, 480), 2700, film.size()) && (is.seconds - 2.0).abs() < 0.3 && is.sound.is_some(), "{} {is:?}", film.title);
            assert!((film.seconds - 2.0).abs() < 0.3 && film.path.extension().is_some_and(|e| e == if film.title == "ready" { "mp4" } else { "m4v" }));
        }
        assert_eq!(go(Some(&ffmpeg), false).there, 3);
        let _ = std::fs::remove_dir_all(&root);
    }
}
