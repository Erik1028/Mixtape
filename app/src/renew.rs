//! What the songs that are on an iPod already can get afterwards: covers, and their words. New songs bring both along,
//! see [`crate::copy`].

use crate::copy::{self, Kind, Outcome, SPARE, Temp, Told};
use crate::cover;
use crate::ipod;
use crate::library::Track;
use crate::lyrics::{self, Answer, Kept, Sheet};
use crate::photo;
use crate::words::t;
use lofty::TextEncoding;
use lofty::config::{ParseOptions, WriteOptions};
use lofty::file::AudioFile;
use lofty::id3::v2::{Frame, FrameId, Id3v2Tag, UnsynchronizedTextFrame};
use lofty::mp4::{Atom, AtomData, AtomIdent, Ilst, Mp4File};
use lofty::mpeg::MpegFile;
use lofty::tag::TagExt;
use mixtape_core::Error;
use mixtape_core::artwork::Picture;
use mixtape_core::pictures::Size;
use mixtape_core::put::Writer;
use mixtape_player::decode::same_sound;
use mixtape_player::guard::guarded;
use std::borrow::Cow;
use std::fs::{self, File};
use std::io::{Cursor, ErrorKind, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering::Relaxed};
use std::sync::mpsc::sync_channel;

/// A song's cover in each of these sizes. None if it has none; it isn't looked for on the internet now.
pub fn picture(song: &Track, sizes: &[Size]) -> Option<Vec<Picture>> {
    let image = photo::on_black(&cover::known(song).filter(|_| !sizes.is_empty())?);
    Some(sizes.iter().map(|s| photo::fit(&image, s)).collect())
}

/// So many bytes a cover takes up on the iPod.
pub fn room(sizes: &[Size]) -> u64 {
    sizes.iter().map(|s| s.width as u64 * s.height as u64 * 2).sum()
}

fn failed(root: &Path, why: &Error) -> Option<String> {
    match why {
        _ if !root.join("iPod_Control").is_dir() => Some(t("The iPod was disconnected").into()),
        Error::Io(e) if e.kind() == ErrorKind::StorageFull => Some(t("The iPod is full").into()),
        _ => None,
    }
}

/// Go through all songs of an iPod: `make` gets something ready for one, several at a time, and `put` puts it there and
/// says whether that song has something new now.
fn each<R: Send>(root: &Path, kind: Kind, stop: &AtomicBool, tell: &dyn Fn(Told), make: impl Fn(&mixtape_core::read::Track, &Track) -> R + Sync, mut put: impl FnMut(&mut Writer, u32, &Path, R, &mut Outcome) -> bool, begin: impl FnOnce(&mut Writer) -> Result<(), String>) -> Outcome {
    let mut outcome = Outcome { kind, ..Outcome::default() };
    let mut writer = match copy::open(root).and_then(|mut w| begin(&mut w).map(|()| w)) {
        Ok(writer) => writer,
        Err(why) => return Outcome { trouble: Some(why), ..outcome },
    };
    let library = match writer.library() {
        Ok(library) => library,
        Err(why) => return Outcome { trouble: Some(why.to_string()), ..outcome },
    };
    let device = writer.device().clone();
    let songs: Vec<_> = library.tracks.iter().filter(|t| !t.is_video()).filter_map(|t| {
        let file = device.file(t.location.as_deref()?).filter(|f| f.is_file())?;
        Some((t, Track::on_ipod(t, file, false)))
    }).collect();
    tell(Told::Of(songs.len()));
    let go_on = || !stop.load(Relaxed);
    let next = AtomicUsize::new(0);
    let (ready, come) = sync_channel(4);
    std::thread::scope(|s| {
        for _ in 0..3.min(songs.len()) {
            let (ready, next, songs, make) = (ready.clone(), &next, &songs, &make);
            s.spawn(move || {
                while go_on() {
                    let i = next.fetch_add(1, Relaxed);
                    let Some((listed, song)) = songs.get(i) else { break };
                    if ready.send((i, make(listed, song))).is_err() {
                        break;
                    }
                }
            });
        }
        drop(ready);
        let come = come; // gone at the end of this block, or a thread would wait for ever to hand over what it has
        for done in 0.. {
            let Ok((i, made)) = come.recv() else { break };
            if !go_on() {
                break;
            }
            let (listed, song) = &songs[i];
            tell(Told::At(done, song.title.clone()));
            if put(&mut writer, listed.id, &song.path, made, &mut outcome) {
                outcome.copied += 1;
            }
            if outcome.trouble.is_some() {
                break;
            }
        }
        outcome.stopped = !go_on();
        stop.store(true, Relaxed);
    });
    if outcome.copied > 0 {
        tell(Told::At(songs.len(), String::new()));
        match writer.save() {
            Ok(saved) if kind == Kind::Covers && saved.no_covers.is_some() => (outcome.copied, outcome.trouble) = (0, saved.no_covers),
            Ok(_) => {}
            Err(why) => {
                outcome.copied = 0;
                let is_said = root.join("iPod_Control").is_dir() || matches!(why, Error::NotRestored(_));
                outcome.trouble = Some(if is_said { why.to_string() } else { t("The iPod was disconnected before its song list was written").into() });
            }
        }
    }
    outcome
}

/// All songs there get the cover that is in their file, or that was found for their album. Those without one keep what
/// they have.
pub fn covers(root: &Path, stop: &AtomicBool, tell: &dyn Fn(Told)) -> Outcome {
    let sizes = std::sync::OnceLock::new();
    let begin = |writer: &mut Writer| {
        let all = writer.cover_sizes();
        let why = if all.is_empty() { Err(writer.no_covers().unwrap_or(t("This iPod shows no covers").into())) } else { Ok(()) };
        let _ = sizes.set(all);
        why
    };
    let all = || sizes.get().map_or(&[][..], |s| &s[..]);
    let put = |writer: &mut Writer, id, _: &Path, ready: Option<Vec<Picture>>, outcome: &mut Outcome| {
        let Some(ready) = ready else {
            outcome.without += 1;
            return false;
        };
        if ipod::space(root).is_some_and(|(free, _)| free < room(all()) + SPARE) {
            outcome.trouble = Some(t("The iPod is full").into());
            return false;
        }
        writer.set_cover(id, &ready).unwrap_or_else(|why| {
            outcome.trouble = Some(failed(root, &why).unwrap_or_else(|| why.to_string()));
            false
        })
    };
    each(root, Kind::Covers, stop, tell, |_, song| picture(song, all()), put, begin)
}

/// What was found for a song.
enum Words {
    /// It has some.
    There,
    /// Its file has some, but its iPod wasn't told.
    Untold,
    /// The song with its words, ready.
    Ready(Temp),
    Nothing,
}

/// The songs that have no words get them, to be read on the iPod. `online`: they may be looked for on the internet.
pub fn words(root: &Path, kept: &Kept, online: bool, stop: &AtomicBool, tell: &dyn Fn(Told)) -> Outcome {
    let temp = crate::copy::aside("renewed");
    let _ = fs::create_dir_all(&temp);
    // If the internet doesn't answer any more, the rest don't wait for it.
    let unheard = AtomicUsize::new(0);
    let make = |listed: &mixtape_core::read::Track, song: &Track| {
        if listed.has_lyrics {
            return Words::There;
        }
        if has_words(&song.path) {
            return Words::Untold;
        }
        let answer = lyrics::find(song, kept, online && unheard.load(Relaxed) < 5, false, &|| !stop.load(Relaxed));
        match answer {
            Answer::Found(_) | Answer::Nothing => unheard.store(0, Relaxed),
            Answer::Unheard => drop(unheard.fetch_add(1, Relaxed)),
            Answer::NotAsked => {}
        }
        let Answer::Found(sheet) = answer else { return Words::Nothing };
        with_words(&song.path, &sheet, &temp.join(format!("{}", listed.id))).map_or(Words::Nothing, Words::Ready)
    };
    let new = root.join("iPod_Control").join("Music").join("mixtape.new");
    let put = |writer: &mut Writer, id, file: &Path, words: Words, outcome: &mut Outcome| {
        let size = match words {
            Words::There => {
                outcome.there += 1;
                return false;
            }
            Words::Nothing => {
                outcome.without += 1;
                return false;
            }
            Words::Untold => fs::metadata(file).map_or(0, |m| m.len() as u32),
            Words::Ready(ready) => match instead(root, &ready.0, file, &new) {
                Ok(size) => size,
                Err(why) => {
                    outcome.trouble = failed(root, &why);
                    outcome.without += outcome.trouble.is_none() as usize;
                    return false;
                }
            },
        };
        writer.database().set_lyrics(id, size)
    };
    let outcome = each(root, Kind::Words, stop, tell, make, put, |_| Ok(()));
    let _ = fs::remove_dir(&temp);
    let _ = fs::remove_file(&new);
    outcome
}

/// This file instead of that one on the iPod, which is whole at any moment. How long it is.
fn instead(root: &Path, from: &Path, file: &Path, new: &Path) -> Result<u32, Error> {
    let bytes = fs::read(from)?;
    if ipod::space(root).is_some_and(|(free, _)| free < bytes.len() as u64 + SPARE) {
        return Err(std::io::Error::from(ErrorKind::StorageFull).into());
    }
    let mut to = File::create(new)?;
    to.write_all(&bytes)?;
    to.sync_all()?;
    drop(to);
    fs::rename(new, file)?;
    mixtape_core::safe_write::settle(file)?;
    Ok(bytes.len() as u32)
}

fn ending(path: &Path) -> String {
    path.extension().unwrap_or_default().to_string_lossy().to_ascii_lowercase()
}

fn has_words(file: &Path) -> bool {
    lyrics::inside(file).is_some_and(|t| !t.trim().is_empty())
}

/// Only the words, one line under the other, as iTunes gives them to an iPod.
fn plain(sheet: &Sheet) -> String {
    let mut lines: Vec<&str> = sheet.lines.iter().map(|l| l.text.trim()).collect();
    lines.dedup_by(|a, b| a.is_empty() && b.is_empty());
    lines.join("\r").trim_matches('\r').to_string()
}

/// A copy of a song that has these words in it. None if a file of its kind can't have any.
pub fn with_words(song: &Path, sheet: &Sheet, to: &Path) -> Option<Temp> {
    let text = plain(sheet);
    if text.is_empty() {
        return None;
    }
    let made = Temp(to.with_extension(ending(song)));
    let write = || -> Option<()> {
        let mut all = Cursor::new(fs::read(song).ok()?);
        let how = WriteOptions::new().use_id3v23(true);
        match ending(song).as_str() {
            "mp3" => {
                let mut tag = MpegFile::read_from(&mut all, ParseOptions::new()).ok()?.id3v2_mut().map_or_else(Id3v2Tag::new, std::mem::take);
                // Only one: an iPod takes whichever comes first.
                let _ = tag.remove(&FrameId::Valid(Cow::Borrowed("USLT"))).count();
                tag.insert(Frame::UnsynchronizedText(UnsynchronizedTextFrame::new(TextEncoding::UTF16, *b"eng", "", text.clone())));
                all.set_position(0);
                tag.save_to(&mut all, how).ok()?;
            }
            "m4a" | "m4b" => {
                let mut tag = Mp4File::read_from(&mut all, ParseOptions::new()).ok()?.ilst_mut().map_or_else(Ilst::new, std::mem::take);
                tag.replace_atom(Atom::new(AtomIdent::Fourcc(*b"\xa9lyr"), AtomData::UTF8(text.clone())));
                all.set_position(0);
                tag.save_to(&mut all, how).ok()?;
            }
            _ => return None,
        }
        fs::write(&made.0, all.into_inner()).ok()?;
        (same_sound(song, &made.0).ok()? && has_words(&made.0)).then_some(())
    };
    guarded(write).flatten().map(|()| made)
}

/// The words of a song of this computer, if they are here: where its copy with them is.
pub fn copy_with_words(song: &Track, file: &Path, kept: &Kept, to: PathBuf) -> Option<Temp> {
    match lyrics::find(song, kept, false, false, &|| true) {
        Answer::Found(sheet) => with_words(file, &sheet, &to),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::copy::tests::{empty_list, wav};
    use crate::library::Track;
    use mixtape_core::device::Generation;
    use mixtape_core::put::Song;
    use mixtape_core::read::Library;

    fn sheet(text: &str) -> Sheet {
        lyrics::parse(text, 60.0).unwrap()
    }

    #[test]
    fn words_are_plain_on_an_ipod() {
        assert_eq!(plain(&sheet("[00:00.50]\n[00:01.00]One\n[00:02.00]\n[00:03.00]\n[00:04.00]Tűz \n[00:09.00]")), "One\r\rTűz");
        assert!(with_words(Path::new("a.mp3"), &Sheet::default(), Path::new("b")).is_none());
    }

    /// A pretend iPod with a color screen, and the songs of `make` on it.
    fn ipod(name: &str, make: &dyn Fn(&Path) -> Vec<(PathBuf, &'static str)>) -> PathBuf {
        let root = crate::album::tests::ipod(name);
        std::fs::create_dir_all(root.join("iPod_Control/iTunes")).unwrap();
        std::fs::create_dir_all(root.join("iPod_Control/Music/F00")).unwrap();
        std::fs::write(root.join("iPod_Control/iTunes/iTunesDB"), empty_list()).unwrap();
        let mut writer = copy::open(&root).unwrap();
        for (file, title) in make(&root) {
            let song = Song { title: title.into(), artist: "Artist".into(), album: "Album".into(), length_ms: 1000, ..Song::default() };
            writer.add(&file, &song, &|| true, &mut |_| {}).unwrap();
        }
        writer.save().unwrap();
        root
    }

    fn library(root: &Path) -> Library {
        Library::read(&std::fs::read(root.join("iPod_Control/iTunes/iTunesDB")).unwrap()).unwrap()
    }

    #[test]
    fn songs_get_their_words_and_covers_afterwards() {
        let Some(ffmpeg) = copy::ffmpeg(None) else { return };
        let make = |root: &Path| {
            let here = root.join("here");
            std::fs::create_dir_all(&here).unwrap();
            wav(&here.join("a.wav"), 44100, 2);
            image::RgbImage::from_pixel(90, 90, image::Rgb([200, 0, 0])).save(here.join("red.png")).unwrap();
            let run = |args: &[&str]| {
                let done = copy::tests::quiet(&ffmpeg).current_dir(&here).args(["-v", "error", "-y"]).args(args).output().unwrap();
                assert!(done.status.success(), "{args:?} {}: {}", done.status, String::from_utf8_lossy(&done.stderr));
            };
            run(&["-i", "a.wav", "-i", "red.png", "-map", "0:a", "-map", "1:v", "-c:v", "copy", "-disposition:v", "attached_pic", "one.mp3"]);
            run(&["-i", "a.wav", "-c:a", "aac", "two.m4a"]);
            run(&["-i", "a.wav", "three.mp3"]);
            vec![(here.join("one.mp3"), "One"), (here.join("two.m4a"), "Két"), (here.join("three.mp3"), "Three"), (here.join("a.wav"), "Four")]
        };
        let root = ipod("renew", &make);
        let kept = Kept { here: root.join("words"), other: None };
        std::fs::create_dir_all(&kept.here).unwrap();
        for title in ["One", "Két", "Four"] {
            let mut song = Track::named(title, "Artist", "Album");
            song.seconds = 1.0;
            lyrics::choose(&song, &kept, "[00:00.10]Első sor\n[00:00.50]Second line");
        }
        let go = |stop: bool| words(&root, &kept, false, &AtomicBool::new(stop), &|_| {});
        let before = std::fs::read(root.join("iPod_Control/iTunes/iTunesDB")).unwrap();
        let stopped = go(true);
        assert!(stopped.stopped && stopped.copied == 0 && std::fs::read(root.join("iPod_Control/iTunes/iTunesDB")).unwrap() == before);

        // One kind of file can't have any; and for one there are none.
        let first = go(false);
        assert_eq!((first.copied, first.there, first.without, &first.trouble), (2, 0, 2, &None));
        let device = copy::open(&root).unwrap().device().clone();
        for t in &library(&root).tracks {
            let file = device.file(t.location.as_deref().unwrap()).unwrap();
            let has = matches!(t.title.as_deref(), Some("One" | "Két"));
            assert_eq!((t.has_lyrics, t.file_size as u64), (has, std::fs::metadata(&file).unwrap().len()), "{:?}", t.title);
            assert_eq!(lyrics::inside(&file).map(|t| t.replace('\r', "\n")), has.then(|| "Első sor\nSecond line".to_string()));
        }
        let again = go(false);
        assert_eq!((again.copied, again.there, again.without), (0, 2, 2));
        // The iPod was pulled out before it was told: it is told now.
        let song = library(&root).tracks.iter().find(|t| t.title.as_deref() == Some("Three")).unwrap().clone();
        let file = device.file(song.location.as_deref().unwrap()).unwrap();
        let made = with_words(&file, &sheet("Words"), &root.join("made")).unwrap();
        std::fs::copy(&made.0, &file).unwrap();
        assert_eq!(go(false).copied, 1);
        let now = library(&root).tracks.iter().find(|t| t.title.as_deref() == Some("Three")).unwrap().clone();
        assert!(now.has_lyrics && now.file_size as u64 == std::fs::metadata(&file).unwrap().len());
        assert!(!root.join("iPod_Control/Music/mixtape.new").exists());

        // The cover in the file; the others have none.
        let covered = covers(&root, &AtomicBool::new(false), &|_| {});
        assert_eq!((covered.copied, covered.without, &covered.trouble), (1, 3, &None));
        let sizes = mixtape_core::pictures::sizes(mixtape_core::pictures::Of::Songs, Generation::Video);
        let small = std::fs::metadata(root.join("iPod_Control/Artwork").join(format!("F{}_1.ithmb", sizes[0].kind))).unwrap().len();
        assert_eq!(small, sizes[0].width as u64 * sizes[0].height as u64 * 2);
        let there = crate::ipod::look(&root, &root).unwrap();
        assert!(there.shows_covers && there.shows_words);
        let one = there.songs.iter().find(|s| s.title == "One").unwrap();
        let seen = cover::on_ipod(one).unwrap();
        let middle = seen.get_pixel(seen.width() / 2, seen.height() / 2).0;
        assert!(middle[0] > 180 && middle[1] < 20, "{middle:?}");
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn an_ipod_without_colors_gets_no_covers() {
        let root = ipod("grey", &|_| vec![]);
        std::fs::write(root.join("iPod_Control/Device/SysInfo"), "ModelNumStr: M9807\n").unwrap();
        let outcome = covers(&root, &AtomicBool::new(false), &|_| {});
        assert_eq!((outcome.copied, outcome.trouble.as_deref()), (0, Some("This iPod shows no covers")));
        let there = crate::ipod::look(&root, &root).unwrap();
        assert!(!there.shows_covers && !there.shows_words);
        let _ = std::fs::remove_dir_all(&root);
    }
}
