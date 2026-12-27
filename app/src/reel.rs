//! The moving picture of a video, by Windows' own decoders or by ffmpeg, on a thread of its own. Its sound is played like any song's,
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
    /// This one can't be shown. It may be heard all the same.
    Broken,
}

#[derive(Default)]
struct Shared {
    gone: AtomicBool,
    latest: Mutex<Shown>,
    /// It was told that there is a new one, and nobody has looked yet.
    told: AtomicBool,
    help: film::Help,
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
        let run = move || match film::Film::open(&path, &theirs.help) {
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
        self.shared.help.end();
        // Where another program reads the file it is ended by now. It may take a moment to be gone, and the window doesn't
        // wait for that.
        if let Some(thread) = self.thread.take().filter(|_| cfg!(windows)) {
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

/// By ffmpeg, which writes the bare pictures into a pipe and waits when nobody takes them.
#[cfg(not(windows))]
mod film {
    use super::Frame;
    use std::io::{BufRead, BufReader, Read};
    use std::path::{Path, PathBuf};
    use std::process::{Child, ChildStdout, Command, Stdio};
    use std::sync::{Mutex, PoisonError};
    use std::time::{Duration, Instant};

    /// The desktop is asked to leave the screen on, until this wasn't called for a while.
    pub fn stay_awake() {
        static ASKED: Mutex<Option<Instant>> = Mutex::new(None);
        if ASKED.lock().unwrap_or_else(PoisonError::into_inner).replace(Instant::now()).is_none() {
            std::thread::spawn(|| keep_awake(&ASKED, Duration::from_secs(30), "A video plays"));
        }
    }

    fn keep_awake(asked: &Mutex<Option<Instant>>, long: Duration, why: &str) {
        const WHO: &str = "org.freedesktop.ScreenSaver";
        const PLACE: &str = "/org/freedesktop/ScreenSaver";
        let ask = async {
            let line = zbus::Connection::session().await?;
            let number: u32 = line.call_method(Some(WHO), PLACE, Some(WHO), "Inhibit", &("Mixtape", why)).await?.body().deserialize()?;
            zbus::Result::Ok((line, number))
        };
        let Ok((line, number)) = zbus::block_on(ask) else {
            // Others have a program for it, which has to be started again and again.
            let _ = crate::outside::program("xdg-screensaver").arg("reset").stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null()).status();
            *asked.lock().unwrap_or_else(PoisonError::into_inner) = None;
            return;
        };
        loop {
            std::thread::sleep(long / 30);
            let mut asked = asked.lock().unwrap_or_else(PoisonError::into_inner);
            if asked.is_none_or(|a| a.elapsed() > long) {
                *asked = None;
                break;
            }
        }
        let _ = zbus::block_on(line.call_method(Some(WHO), PLACE, Some(WHO), "UnInhibit", &(number,)));
    }

    /// The ffmpeg that runs, if one does. Whoever closes the film ends it, also while it is still looking for its place.
    #[derive(Default)]
    pub struct Help(Mutex<(bool, Option<Child>)>);

    impl Help {
        /// No more from now on.
        pub fn end(&self) {
            let mut now = self.0.lock().unwrap_or_else(PoisonError::into_inner);
            now.0 = true;
            now.1.as_mut().map(Child::kill);
        }

        /// This one instead of the one before.
        fn start(&self, command: &mut Command) -> Option<ChildStdout> {
            self.stop();
            let mut now = self.0.lock().unwrap_or_else(PoisonError::into_inner);
            if now.0 {
                return None;
            }
            let mut ffmpeg = command.spawn().ok()?;
            let from = ffmpeg.stdout.take();
            now.1 = Some(ffmpeg);
            from
        }

        fn stop(&self) {
            let one = self.0.lock().unwrap_or_else(PoisonError::into_inner).1.take();
            if let Some(mut ffmpeg) = one {
                let _ = ffmpeg.kill();
                let _ = ffmpeg.wait();
            }
        }
    }

    #[derive(Clone, Copy, Debug, PartialEq)]
    struct Form {
        width: usize,
        height: usize,
        /// Pictures in a second, and how wide a pixel is.
        rate: f64,
        pixel: f32,
    }

    struct Run {
        from: BufReader<ChildStdout>,
        form: Form,
    }

    pub struct Film<'a> {
        help: &'a Help,
        program: PathBuf,
        path: PathBuf,
        run: Run,
        /// Where this run began, and how many came since.
        begun: f64,
        count: u32,
        is_over: bool,
    }

    impl Drop for Film<'_> {
        fn drop(&mut self) {
            self.help.stop();
        }
    }

    /// Its first line: "YUV4MPEG2 W640 H480 F30:1 Ip A1:1 C420jpeg".
    fn form(line: &str) -> Option<Form> {
        let mut words = line.trim_end().split(' ');
        words.next().filter(|w| *w == "YUV4MPEG2")?;
        let mut form = Form { width: 0, height: 0, rate: 0.0, pixel: 1.0 };
        for word in words {
            let (what, is) = word.split_at_checked(1)?;
            let part = || is.split_once(':').and_then(|(a, b)| Some(a.parse::<f64>().ok()? / b.parse::<f64>().ok()?)).filter(|n| n.is_finite() && *n > 0.0);
            match what {
                "W" => form.width = is.parse().ok()?,
                "H" => form.height = is.parse().ok()?,
                "F" => form.rate = part()?,
                "A" => form.pixel = part().unwrap_or(1.0) as f32,
                _ => {}
            }
        }
        ((1..=8192).contains(&form.width) && (1..=8192).contains(&form.height) && form.rate > 0.0).then_some(form)
    }

    fn run(help: &Help, program: &Path, path: &Path, at: f64) -> Option<Run> {
        // Not more than a screen can show; and always the same kind of colors. All of it has to be known to ffmpeg 4.4, too.
        let look = "scale=w='min(iw,1920)':h=-2:out_color_matrix=bt709:out_range=tv,format=yuv420p";
        let mut ask = crate::outside::program(program);
        ask.args(["-v", "quiet", "-nostdin", "-ss", &format!("{:.6}", at.max(0.0)), "-i"]).arg(path);
        ask.args(["-map", "0:v:0", "-an", "-sn", "-vf", look, "-fpsmax", "60", "-f", "yuv4mpegpipe", "pipe:1"]).stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::null());
        let from = BufReader::with_capacity(1 << 20, help.start(&mut ask)?);
        let mut run = Run { from, form: Form { width: 0, height: 0, rate: 0.0, pixel: 1.0 } };
        let mut line = vec![];
        (&mut run.from).take(1000).read_until(b'\n', &mut line).ok()?;
        run.form = form(std::str::from_utf8(&line).ok()?)?;
        Some(run)
    }

    impl Film<'_> {
        pub fn open<'a>(path: &Path, help: &'a Help) -> Option<Film<'a>> {
            let program = crate::copy::ffmpeg(crate::copy::CHOSEN.get().map(|c| c.as_path()))?;
            let path = std::path::absolute(path).ok()?;
            let Some(run) = run(help, &program, &path, 0.0) else {
                help.stop();
                return None;
            };
            Some(Film { help, program, path, run, begun: 0.0, count: 0, is_over: false })
        }
    }

    impl super::Pictures for Film<'_> {
        /// How bright each pixel is, then how blue and how red each four of them are.
        type One = Vec<u8>;

        fn next(&mut self) -> Result<Option<(f64, Vec<u8>)>, ()> {
            if self.is_over {
                return Ok(None);
            }
            let Form { width, height, rate, .. } = self.run.form;
            let mut line = vec![];
            (&mut self.run.from).take(200).read_until(b'\n', &mut line).map_err(drop)?;
            if !line.starts_with(b"FRAME") {
                return Ok(None);
            }
            let mut one = vec![0; width * height + 2 * width.div_ceil(2) * height.div_ceil(2)];
            if self.run.from.read_exact(&mut one).is_err() {
                return Ok(None);
            }
            self.count += 1;
            Ok(Some((self.begun + (self.count - 1) as f64 / rate, one)))
        }

        fn seek(&mut self, at: f64) -> Result<(), ()> {
            // After the end nothing comes, not even what it is like.
            let new = run(self.help, &self.program, &self.path, at);
            self.is_over = new.is_none();
            if let Some(run) = new {
                (self.run, self.begun, self.count) = (run, at.max(0.0), 0);
            }
            Ok(())
        }

        fn frame(&self, one: &Vec<u8>) -> Option<Frame> {
            let Form { width, height, pixel, .. } = self.run.form;
            let (half, rows) = (width.div_ceil(2), height.div_ceil(2));
            let (light, colors) = one.split_at_checked(width * height)?;
            let (blue, red) = colors.split_at_checked(half * rows)?;
            let mut pixels = vec![255; width * height * 4];
            for (y, row) in pixels.chunks_exact_mut(width * 4).enumerate() {
                let (light, blue, red) = (&light[y * width..][..width], &blue[y / 2 * half..][..half], &red[y / 2 * half..][..half]);
                for (((two, light), u), v) in row.chunks_mut(8).zip(light.chunks(2)).zip(blue).zip(red) {
                    // In parts of 1024, as television has them.
                    let (u, v) = (*u as i32 - 128, *v as i32 - 128);
                    let (b, g, r) = (2163 * u, -218 * u - 546 * v, 1836 * v);
                    for (p, l) in two.chunks_exact_mut(4).zip(light) {
                        let l = 1192 * (*l as i32 - 16) + 512;
                        [p[0], p[1], p[2]] = [b, g, r].map(|c| ((l + c) >> 10).clamp(0, 255) as u8);
                    }
                }
            }
            Some(Frame { width, height, shape: width as f32 * pixel / height as f32, pixels })
        }
    }

    /// A desktop that is only made up, if there is a line to talk to one on.
    #[test]
    fn the_screen_stays_on_until_the_film_ends() {
        use std::sync::Arc;
        #[derive(Clone, Default)]
        struct Screen(Arc<Mutex<Vec<String>>>);
        #[zbus::interface(name = "org.freedesktop.ScreenSaver")]
        impl Screen {
            // Other tests may ask for it at the same time.
            fn inhibit(&self, who: String, why: String) -> u32 {
                if why != "A test" {
                    return 1;
                }
                self.0.lock().unwrap().push(who);
                7
            }
            fn un_inhibit(&self, number: u32) {
                if number != 1 {
                    self.0.lock().unwrap().push(number.to_string());
                }
            }
        }
        let screen = Screen::default();
        let begin = zbus::connection::Builder::session().name("org.freedesktop.ScreenSaver").serve_at("/org/freedesktop/ScreenSaver", screen.clone()).build();
        let (is_over, seen) = (std::sync::atomic::AtomicBool::new(false), || screen.0.lock().unwrap().clone());
        let (there, ready) = std::sync::mpsc::channel();
        let asked = Mutex::new(None);
        std::thread::scope(|s| {
            s.spawn(|| {
                zbus::block_on(async {
                    let line = begin.await;
                    let _ = there.send(line.is_ok());
                    let mut many = 0;
                    // It answers as long as this waits.
                    while line.is_ok() && !is_over.load(std::sync::atomic::Ordering::Relaxed) && many < 1000 {
                        let line = line.as_ref().unwrap();
                        let _ = line.call_method(Some("org.freedesktop.DBus"), "/org/freedesktop/DBus", Some("org.freedesktop.DBus"), "GetId", &()).await;
                        std::thread::sleep(Duration::from_millis(5));
                        many += 1;
                    }
                })
            });
            if ready.recv() != Ok(true) {
                return;
            }
            *asked.lock().unwrap() = Some(Instant::now());
            s.spawn(|| {
                keep_awake(&asked, Duration::from_millis(600), "A test");
                is_over.store(true, std::sync::atomic::Ordering::Relaxed);
            });
            std::thread::sleep(Duration::from_millis(400));
            assert_eq!(seen(), ["Mixtape"]);
            *asked.lock().unwrap() = Some(Instant::now());
            std::thread::sleep(Duration::from_millis(400));
            assert_eq!(seen(), ["Mixtape"]);
        });
        assert!(seen().is_empty() || seen() == ["Mixtape", "7"], "{:?}", seen());
    }

    #[test]
    fn what_it_says_first() {
        let is = |width, height, rate, pixel| Some(Form { width, height, rate, pixel });
        assert_eq!(form("YUV4MPEG2 W640 H480 F30000:1001 Ip A4:3 C420jpeg XYSCSS=420JPEG\n"), is(640, 480, 30000.0 / 1001.0, 4.0 / 3.0));
        assert_eq!(form("YUV4MPEG2 W2 H2 F25:1 A0:0"), is(2, 2, 25.0, 1.0));
        assert!([form(""), form("YUV4MPEG2 W0 H2 F25:1"), form("YUV4MPEG2 W2 H2"), form("YUV4MPEG2 W2 H2 F1:0"), form("RIFF")].iter().all(|f| f.is_none()));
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

    /// It is all in this program.
    #[derive(Default)]
    pub struct Help;

    impl Help {
        pub fn end(&self) {}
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
        pub fn open(path: &std::path::Path, _: &Help) -> Option<Film> {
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
    fn a_real_one() {
        let Some(ffmpeg) = crate::copy::ffmpeg(None) else { return };
        let file = std::env::temp_dir().join(format!("mixtape-reel-{}.m4v", std::process::id()));
        // Red for a second, then blue; not as high as its decoder makes it.
        let args = ["-v", "error", "-y", "-f", "lavfi", "-i", "color=red:s=320x180:r=25:d=1", "-f", "lavfi", "-i", "color=blue:s=320x180:r=25:d=2", "-filter_complex", "[0][1]concat=n=2:v=1", "-c:v", "libx264", "-profile:v", "baseline", "-pix_fmt", "yuv420p", "-f", "mp4"];
        assert!(crate::copy::tests::quiet(&ffmpeg).args(args).arg(&file).status().unwrap().success());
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
