//! The moving picture of a video, by Windows' own decoders, on a thread of its own. Its sound is played like any song's,
//! by the player: this keeps up with where that is, wherever it jumps to.

use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};
use std::sync::{Arc, Mutex};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

/// One picture of it: rows from the top, four bytes for a pixel, blue first.
pub struct Frame {
    pub width: usize,
    pub height: usize,
    /// How wide it is to be shown, if it is 1 high: its pixels needn't be squares.
    pub shape: f32,
    pub pixels: Vec<u8>,
}

#[derive(Clone, Default)]
pub enum Shown {
    /// Nothing yet.
    #[default]
    Nothing,
    Frame(Arc<Frame>),
    /// Windows can't show this one. It may be heard all the same.
    Broken,
}

#[derive(Default)]
struct Shared {
    gone: AtomicBool,
    latest: Mutex<Shown>,
    /// It was told that there is a new one, and nobody has looked yet.
    told: AtomicBool,
}

pub struct Reel {
    shared: Arc<Shared>,
    thread: Option<JoinHandle<()>>,
}

impl Reel {
    /// `clock` says where the sound is, and whether it goes on; None as long as it is being opened. `tell` is called when
    /// there is a new picture.
    pub fn open(path: PathBuf, clock: impl Fn() -> Option<(f64, bool)> + Send + 'static, tell: impl Fn() + Send + 'static) -> Reel {
        let shared = Arc::new(Shared::default());
        let ours = shared.clone();
        let show = move |what| {
            *ours.latest.lock().unwrap_or_else(|e| e.into_inner()) = what;
            if !ours.told.swap(true, Relaxed) {
                tell();
            }
        };
        let theirs = shared.clone();
        let run = move || match film::Film::open(&path) {
            Some(mut film) => go_on(&mut film, &clock, &|| theirs.gone.load(Relaxed), &|f| show(f.map_or(Shown::Broken, |f| Shown::Frame(Arc::new(f)))), std::thread::sleep),
            None => show(Shown::Broken),
        };
        Reel { shared, thread: std::thread::Builder::new().name("reel".into()).spawn(run).ok() }
    }

    pub fn latest(&self) -> Shown {
        self.shared.told.store(false, Relaxed);
        self.shared.latest.lock().unwrap_or_else(|e| e.into_inner()).clone()
    }
}

impl Drop for Reel {
    /// The file is let go of: the iPod it is on may be about to leave.
    fn drop(&mut self) {
        self.shared.gone.store(true, Relaxed);
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}

/// Where pictures come from, one after the other.
trait Pictures {
    type One;
    /// The next one, and when it is to be seen. None at the end.
    fn next(&mut self) -> Result<Option<(f64, Self::One)>, ()>;
    /// To the last place before this one where it can be entered.
    fn seek(&mut self, at: f64) -> Result<(), ()>;
    fn frame(&self, one: &Self::One) -> Option<Frame>;
}

/// Shows each picture when it is its time. None is shown if it can't go on.
fn go_on<P: Pictures>(film: &mut P, clock: &dyn Fn() -> Option<(f64, bool)>, gone: &dyn Fn() -> bool, show: &dyn Fn(Option<Frame>), rest: fn(Duration)) {
    const SOON: f64 = 0.004;
    // The one that comes next; the last one that wasn't shown; and whether nothing was shown yet from this place on.
    let (mut next, mut spare, mut fresh, mut ended) = (None, None, true, false);
    let (mut before, mut seen, mut awake) = ((0.0, Instant::now()), Instant::now(), None::<Instant>);
    while !gone() {
        let Some((at, playing)) = clock() else {
            rest(Duration::from_millis(10));
            continue;
        };
        let now = Instant::now();
        let passed = (now - before.1).as_secs_f64();
        let jumps = at < before.0 - 0.2 || at > before.0 + passed + 0.7;
        before = (at, now);
        // Nobody touches anything while watching: the screen isn't to go dark for that.
        if playing && awake.is_none_or(|a| a.elapsed() > Duration::from_secs(20)) {
            film::stay_awake();
            awake = Some(now);
        }
        if jumps {
            if film.seek(at).is_err() {
                return show(None);
            }
            (next, spare, fresh, ended) = (None, None, true, false);
        }
        if next.is_none() && !ended {
            match film.next() {
                Ok(Some(one)) => next = Some(one),
                Ok(None) => ended = true,
                Err(()) => return show(None),
            }
        }
        let wait = match next.take() {
            Some((when, one)) if when <= at + SOON || fresh && when > at => {
                // Those that are late are left out. If all are, one is shown now and then.
                let is_late = when < at - 0.06 && (fresh || seen.elapsed() < Duration::from_millis(200));
                if is_late {
                    spare = Some(one);
                } else {
                    if let Some(frame) = film.frame(&one) {
                        show(Some(frame));
                    }
                    (spare, fresh, seen) = (None, false, Instant::now());
                }
                continue;
            }
            Some((when, one)) => {
                next = Some((when, one));
                if playing { when - at } else { 0.03 }
            }
            None => {
                // It ends with one that came too early.
                if let Some(frame) = spare.take().and_then(|one| film.frame(&one)) {
                    show(Some(frame));
                }
                0.03
            }
        };
        rest(Duration::from_secs_f64(wait.clamp(0.001, 0.03)));
    }
}

#[cfg(not(windows))]
mod film {
    pub struct Film;

    pub fn stay_awake() {}

    impl Film {
        pub fn open(_: &std::path::Path) -> Option<Film> {
            None
        }
    }

    impl super::Pictures for Film {
        type One = ();
        fn next(&mut self) -> Result<Option<(f64, ())>, ()> {
            Err(())
        }
        fn seek(&mut self, _: f64) -> Result<(), ()> {
            Err(())
        }
        fn frame(&self, _: &()) -> Option<super::Frame> {
            None
        }
    }
}

#[cfg(windows)]
#[allow(unsafe_code)]
pub mod film {
    use super::Frame;
    use windows::Win32::Foundation::FreeLibrary;
    use windows::Win32::Media::MediaFoundation::*;
    use windows::Win32::System::Com::StructuredStorage::PROPVARIANT;
    use windows::Win32::System::Com::{COINIT_MULTITHREADED, CoInitializeEx, CoUninitialize};
    use windows::Win32::System::LibraryLoader::{LOAD_LIBRARY_SEARCH_SYSTEM32, LoadLibraryExW};
    use windows::Win32::System::Power::{ES_DISPLAY_REQUIRED, SetThreadExecutionState};
    use windows::core::{GUID, HSTRING, Interface, w};

    pub fn stay_awake() {
        // SAFETY: a plain call; it counts from now until the screen would go dark.
        unsafe { SetThreadExecutionState(ES_DISPLAY_REQUIRED) };
    }

    const PICTURE: u32 = MF_SOURCE_READER_FIRST_VIDEO_STREAM.0 as u32;

    /// Which part of the pixels is to be seen, and how wide one of them is.
    #[derive(Clone, Copy, Default)]
    struct Form {
        width: usize,
        height: usize,
        seen: (usize, usize, usize, usize),
        pixel: f32,
        /// From one row to the next, if the pixels don't say it themselves; below 0 the last one comes first.
        stride: isize,
    }

    pub struct Film {
        reader: IMFSourceReader,
        form: Form,
        // The last to go.
        _begun: Begun,
    }

    /// Windows' media parts are ready for this thread.
    pub struct Begun;

    impl Begun {
        pub fn new() -> Option<Begun> {
            // SAFETY: plain questions; what is loaded is given back. Where there are no such parts, nothing of them is called.
            unsafe {
                for part in [w!("mfplat.dll"), w!("mfreadwrite.dll")] {
                    FreeLibrary(LoadLibraryExW(part, None, LOAD_LIBRARY_SEARCH_SYSTEM32).ok()?).ok()?;
                }
                CoInitializeEx(None, COINIT_MULTITHREADED).ok().ok()?;
                if MFStartup(MF_VERSION, MFSTARTUP_LITE).is_err() {
                    CoUninitialize();
                    return None;
                }
            }
            Some(Begun)
        }
    }

    impl Drop for Begun {
        fn drop(&mut self) {
            // SAFETY: on the thread that began it, and the reader is gone.
            unsafe {
                let _ = MFShutdown();
                CoUninitialize();
            }
        }
    }

    impl Film {
        pub fn open(path: &std::path::Path) -> Option<Film> {
            let begun = Begun::new()?;
            // SAFETY: all of it stays on this thread, and what is given is there until it has answered.
            unsafe {
                let mut wishes = None;
                MFCreateAttributes(&mut wishes, 1).ok()?;
                let wishes = wishes?;
                wishes.SetUINT32(&MF_SOURCE_READER_ENABLE_ADVANCED_VIDEO_PROCESSING, 1).ok()?;
                let reader = MFCreateSourceReaderFromURL(&HSTRING::from(path), &wishes).ok()?;
                reader.SetStreamSelection(MF_SOURCE_READER_ALL_STREAMS.0 as u32, false).ok()?;
                reader.SetStreamSelection(PICTURE, true).ok()?;
                let kind = MFCreateMediaType().ok()?;
                kind.SetGUID(&MF_MT_MAJOR_TYPE, &MFMediaType_Video).ok()?;
                kind.SetGUID(&MF_MT_SUBTYPE, &MFVideoFormat_RGB32).ok()?;
                reader.SetCurrentMediaType(PICTURE, None, &kind).ok()?;
                let form = form(&reader)?;
                Some(Film { reader, form, _begun: begun })
            }
        }
    }

    fn form(reader: &IMFSourceReader) -> Option<Form> {
        // SAFETY: as above; the answer about the part that is seen has these 16 bytes.
        unsafe {
            let kind = reader.GetCurrentMediaType(PICTURE).ok()?;
            let two = |which: &GUID| kind.GetUINT64(which).ok().map(|n| ((n >> 32) as usize, n as u32 as usize));
            let (width, height) = two(&MF_MT_FRAME_SIZE).filter(|(w, h)| (1..=8192).contains(w) && (1..=8192).contains(h))?;
            let mut part = [0; 16];
            let mut seen = (0, 0, width, height);
            if kind.GetBlob(&MF_MT_MINIMUM_DISPLAY_APERTURE, &mut part, None).is_ok() {
                // Each edge is a fraction and a whole number; then the size.
                let edge = |i: usize| i16::from_le_bytes([part[i + 2], part[i + 3]]).max(0) as usize;
                let long = |i: usize| i32::from_le_bytes([part[i], part[i + 1], part[i + 2], part[i + 3]]).max(0) as usize;
                let (x, y, w, h) = (edge(0), edge(4), long(8), long(12));
                if w > 0 && h > 0 && x + w <= width && y + h <= height {
                    seen = (x, y, w, h);
                }
            }
            let pixel = two(&MF_MT_PIXEL_ASPECT_RATIO).filter(|(a, b)| *a > 0 && *b > 0).map_or(1.0, |(a, b)| a as f32 / b as f32);
            let stride = kind.GetUINT32(&MF_MT_DEFAULT_STRIDE).map_or(width as isize * 4, |n| n as i32 as isize);
            Some(Form { width, height, seen, pixel, stride })
        }
    }

    impl super::Pictures for Film {
        type One = IMFSample;

        fn next(&mut self) -> Result<Option<(f64, IMFSample)>, ()> {
            for _ in 0..1000 {
                let (mut flags, mut time, mut sample) = (0, 0, None);
                // SAFETY: it writes into these three, and is done when it returns.
                unsafe { self.reader.ReadSample(PICTURE, 0, None, Some(&mut flags), Some(&mut time), Some(&mut sample)) }.map_err(drop)?;
                let has = |flag: MF_SOURCE_READER_FLAG| flags & flag.0 as u32 != 0;
                if has(MF_SOURCE_READERF_CURRENTMEDIATYPECHANGED) {
                    self.form = form(&self.reader).ok_or(())?;
                }
                if let Some(sample) = sample {
                    return Ok(Some((time as f64 / 1e7, sample)));
                }
                if has(MF_SOURCE_READERF_ENDOFSTREAM) || has(MF_SOURCE_READERF_ERROR) {
                    return Ok(None);
                }
            }
            Err(())
        }

        fn seek(&mut self, at: f64) -> Result<(), ()> {
            let at = PROPVARIANT::from((at.max(0.0) * 1e7) as i64);
            // SAFETY: a number, in the units it is told to be in.
            unsafe { self.reader.SetCurrentPosition(&GUID::zeroed(), &at) }.map_err(drop)
        }

        fn frame(&self, sample: &IMFSample) -> Option<Frame> {
            let Form { width, height, seen: (x, y, w, h), pixel, stride } = self.form;
            let mut pixels = vec![0; w * h * 4];
            // From where the first row begins, `step` bytes to each next one.
            let mut copy = |first: *const u8, step: isize| {
                for (i, row) in pixels.chunks_exact_mut(w * 4).enumerate() {
                    // SAFETY: the callers have made sure that all rows are there; this part is within them.
                    let from = unsafe { std::slice::from_raw_parts(first.offset((y + i) as isize * step).add(x * 4), w * 4) };
                    row.copy_from_slice(from);
                }
            };
            // SAFETY: the pixels are there and stay as they are from "lock" to "unlock". The first kind says itself where the
            // rows are, and has as many as the format says; of the other its length is looked at.
            unsafe {
                let buffer = sample.ConvertToContiguousBuffer().ok()?;
                let (mut first, mut step) = (std::ptr::null_mut(), 0);
                if let Ok(rows) = buffer.cast::<IMF2DBuffer>() && rows.Lock2D(&mut first, &mut step).is_ok() {
                    let is_right = !first.is_null() && step.unsigned_abs() as usize >= width * 4;
                    if is_right {
                        copy(first, step as isize);
                    }
                    let _ = rows.Unlock2D();
                    if !is_right {
                        return None;
                    }
                } else {
                    let mut long = 0;
                    buffer.Lock(&mut first, None, Some(&mut long)).ok()?;
                    let step = stride.unsigned_abs();
                    let is_right = !first.is_null() && step >= width * 4 && step * height <= long as usize;
                    if is_right {
                        copy(if stride < 0 { first.add(step * (height - 1)) } else { first }, stride);
                    }
                    let _ = buffer.Unlock();
                    if !is_right {
                        return None;
                    }
                }
            }
            Some(Frame { width: w, height: h, shape: w as f32 * pixel / h as f32, pixels })
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::{Cell, RefCell};

    /// Ten pictures a second for ten seconds; it can be entered at each whole second.
    struct Ten(usize);

    impl Pictures for Ten {
        type One = usize;
        fn next(&mut self) -> Result<Option<(f64, usize)>, ()> {
            self.0 += 1;
            Ok((self.0 <= 100).then(|| ((self.0 - 1) as f64 / 10.0, self.0 - 1)))
        }
        fn seek(&mut self, at: f64) -> Result<(), ()> {
            self.0 = (at as usize).min(9) * 10;
            Ok(())
        }
        fn frame(&self, one: &usize) -> Option<Frame> {
            Some(Frame { width: *one, height: 1, shape: 1.0, pixels: vec![] })
        }
    }

    /// Which ones are shown while the clock says this, one after the other.
    fn shown(times: &[(f64, bool)]) -> Vec<usize> {
        let (i, all) = (Cell::new(0), RefCell::new(vec![]));
        // Each time it is asked often enough to show all there is to show.
        let clock = || {
            i.set(i.get() + 1);
            Some(times[((i.get() - 1) / 30).min(times.len() - 1)])
        };
        go_on(&mut Ten(0), &clock, &|| i.get() >= times.len() * 30, &|f| all.borrow_mut().push(f.unwrap().width), |_| {});
        all.into_inner()
    }

    #[test]
    fn each_picture_at_its_time() {
        assert_eq!(shown(&[(0.0, true), (0.1, true), (0.25, true), (0.3, true)]), [0, 1, 2, 3]);
        // Paused in the middle of it: the one of that place, or the one that comes next.
        assert_eq!(shown(&[(4.52, false)]), [45]);
        assert_eq!(shown(&[(4.57, false)]), [46]);
        // To another place, and back; the ones on the way aren't shown.
        assert_eq!(shown(&[(0.0, true), (7.0, false), (2.5, false), (2.5, false)]), [0, 70, 25]);
        // To the very end, where nothing comes any more, and to the beginning from there.
        assert_eq!(shown(&[(0.0, true), (10.0, false), (0.0, false)]), [0, 99, 0]);
    }

    /// With a real one, if ffmpeg is there to make it.
    #[test]
    #[cfg(windows)]
    fn a_real_one() {
        let Some(ffmpeg) = crate::copy::ffmpeg(None) else { return };
        let file = std::env::temp_dir().join(format!("mixtape-reel-{}.m4v", std::process::id()));
        // Red for a second, then blue; not as high as its decoder makes it.
        let args = ["-v", "error", "-y", "-f", "lavfi", "-i", "color=red:s=320x180:r=25:d=1", "-f", "lavfi", "-i", "color=blue:s=320x180:r=25:d=2", "-filter_complex", "[0][1]concat=n=2:v=1", "-c:v", "libx264", "-profile:v", "baseline", "-pix_fmt", "yuv420p", "-f", "mp4"];
        assert!(std::process::Command::new(ffmpeg).args(args).arg(&file).status().unwrap().success());
        let at = Arc::new(Mutex::new(0.0));
        let theirs = at.clone();
        let reel = Reel::open(file.clone(), move || Some((*theirs.lock().unwrap(), false)), || {});
        let color = |is: fn([u8; 4]) -> bool| {
            for _ in 0..500 {
                match reel.latest() {
                    Shown::Frame(f) => {
                        assert_eq!((f.width, f.height, f.pixels.len()), (320, 180, 320 * 180 * 4));
                        assert!((f.shape - 16.0 / 9.0).abs() < 0.01);
                        if f.pixels.as_chunks().0.iter().all(|p| is(*p)) {
                            return true;
                        }
                    }
                    Shown::Broken => return false,
                    Shown::Nothing => {}
                }
                std::thread::sleep(Duration::from_millis(10));
            }
            false
        };
        assert!(color(|[b, g, r, _]| r > 220 && g < 40 && b < 40));
        *at.lock().unwrap() = 2.0;
        assert!(color(|[b, g, r, _]| b > 220 && g < 40 && r < 40));
        *at.lock().unwrap() = 0.2;
        assert!(color(|[_, _, r, _]| r > 220));
        drop(reel);
        // It isn't held any more; and what is no video is said to be none.
        std::fs::write(&file, "no video").unwrap();
        let reel = Reel::open(file.clone(), || Some((0.0, false)), || {});
        assert!((0..500).any(|_| { std::thread::sleep(Duration::from_millis(10)); matches!(reel.latest(), Shown::Broken) }));
        drop(reel);
        std::fs::remove_file(&file).unwrap();
    }
}
