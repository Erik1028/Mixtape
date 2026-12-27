//! The desktop's media buttons (MPRIS): the keys on keyboards and headphones, and the little player that desktops show
//! beside the volume. A thread of its own answers the desktop.

use super::Wish;
use crate::library::Track;
use image::RgbaImage;
use std::collections::{HashMap, VecDeque};
use std::path::PathBuf;
use std::sync::{Arc, Mutex, PoisonError};
use std::task::{Poll, Waker};
use zbus::{OwnedVariant, Variant, interface};

const PLACE: &str = "/org/mpris/MediaPlayer2";

type Tell = Arc<dyn Fn(Wish) + Send + Sync>;

enum News {
    Playing(bool),
    Song(Arc<Track>, Option<RgbaImage>),
    Nothing,
}

/// News on their way to the thread, and what wakes it.
#[derive(Default)]
struct Mail {
    waiting: VecDeque<News>,
    waker: Option<Waker>,
}

pub struct Media {
    mail: Arc<Mutex<Mail>>,
    playing: Option<bool>,
}

impl Media {
    /// If the desktop has no such thing only the keys in the window work.
    pub fn new(wish: impl Fn(Wish) + Send + Sync + 'static) -> Option<Media> {
        let mail = Arc::new(Mutex::new(Mail::default()));
        let (theirs, tell): (_, Tell) = (mail.clone(), Arc::new(wish));
        let run = move || drop(zbus::block_on(serve(theirs, tell)));
        std::thread::Builder::new().name("media".into()).spawn(run).ok()?;
        Some(Media { mail, playing: None })
    }

    fn send(&self, news: News) {
        let mut mail = self.mail.lock().unwrap_or_else(PoisonError::into_inner);
        // Only the last song counts, if nobody takes them.
        if mail.waiting.len() > 20 {
            mail.waiting.clear();
        }
        mail.waiting.push_back(news);
        let waker = mail.waker.take();
        drop(mail);
        waker.into_iter().for_each(Waker::wake);
    }

    pub fn show_playing(&mut self, playing: bool) {
        if self.playing != Some(playing) {
            self.playing = Some(playing);
            self.send(News::Playing(playing));
        }
    }

    /// Nothing is there to play.
    pub fn show_nothing(&mut self) {
        self.playing = None;
        self.send(News::Nothing);
    }

    pub fn show_song(&self, track: &Arc<Track>, cover: Option<&RgbaImage>) {
        let small = |c: &RgbaImage| image::imageops::thumbnail(c, 300, (300 * c.height() / c.width().max(1)).max(1));
        self.send(News::Song(track.clone(), cover.map(small)));
    }
}

struct App;

#[interface(name = "org.mpris.MediaPlayer2")]
impl App {
    fn raise(&self) {
        crate::once::call();
    }

    fn quit(&self) {}

    #[zbus(property)]
    fn can_quit(&self) -> bool {
        false
    }

    #[zbus(property)]
    fn can_raise(&self) -> bool {
        true
    }

    #[zbus(property)]
    fn has_track_list(&self) -> bool {
        false
    }

    #[zbus(property)]
    fn identity(&self) -> String {
        "Mixtape".into()
    }

    #[zbus(property)]
    fn desktop_entry(&self) -> String {
        "Mixtape".into()
    }

    #[zbus(property)]
    fn supported_uri_schemes(&self) -> Vec<String> {
        vec![]
    }

    #[zbus(property)]
    fn supported_mime_types(&self) -> Vec<String> {
        vec![]
    }
}

struct Buttons {
    tell: Tell,
    playing: Option<bool>,
    song: Option<Arc<Track>>,
    cover: Option<PathBuf>,
}

#[interface(name = "org.mpris.MediaPlayer2.Player")]
impl Buttons {
    fn next(&self) {
        (self.tell)(Wish::Step(true));
    }

    fn previous(&self) {
        (self.tell)(Wish::Step(false));
    }

    fn pause(&self) {
        (self.tell)(Wish::Playing(false));
    }

    fn stop(&self) {
        (self.tell)(Wish::Playing(false));
    }

    fn play(&self) {
        (self.tell)(Wish::Playing(true));
    }

    fn play_pause(&self) {
        (self.tell)(Wish::Playing(self.playing != Some(true)));
    }

    /// The desktop is told that this can't be done.
    fn seek(&self, _offset: i64) {}

    #[zbus(property)]
    fn playback_status(&self) -> String {
        match (&self.song, self.playing) {
            (None, _) => "Stopped",
            (_, Some(true)) => "Playing",
            _ => "Paused",
        }
        .into()
    }

    #[zbus(property)]
    fn metadata(&self) -> HashMap<String, OwnedVariant> {
        let mut all = HashMap::new();
        let mut put = |name: &str, what: Variant<'_>| drop(OwnedVariant::try_from(what).map(|w| all.insert(name.to_string(), w)));
        let Some(song) = &self.song else { return all };
        put("mpris:trackid", zbus::ObjectPath::from_static_str_unchecked("/app/mixtape/song").into());
        put("xesam:title", song.title.clone().into());
        put("xesam:artist", vec![song.artist.clone()].into());
        put("xesam:album", song.album.clone().into());
        if let Some(cover) = &self.cover {
            put("mpris:artUrl", format!("file://{}", cover.display()).into());
        }
        all
    }

    #[zbus(property)]
    fn rate(&self) -> f64 {
        1.0
    }

    #[zbus(property)]
    fn minimum_rate(&self) -> f64 {
        1.0
    }

    #[zbus(property)]
    fn maximum_rate(&self) -> f64 {
        1.0
    }

    #[zbus(property)]
    fn can_go_next(&self) -> bool {
        self.song.is_some()
    }

    #[zbus(property)]
    fn can_go_previous(&self) -> bool {
        self.song.is_some()
    }

    #[zbus(property)]
    fn can_play(&self) -> bool {
        self.song.is_some()
    }

    #[zbus(property)]
    fn can_pause(&self) -> bool {
        self.song.is_some()
    }

    #[zbus(property)]
    fn can_seek(&self) -> bool {
        false
    }

    #[zbus(property)]
    fn can_control(&self) -> bool {
        true
    }
}

/// Runs until the program ends.
async fn serve(mail: Arc<Mutex<Mail>>, tell: Tell) -> zbus::Result<()> {
    let line = zbus::connection::Builder::session().serve_at(PLACE, App).serve_at(PLACE, Buttons { tell, playing: None, song: None, cover: None }).build().await?;
    // A second Mixtape, with other settings, has another name.
    if line.request_name("org.mpris.MediaPlayer2.mixtape").await.is_err() {
        line.request_name(format!("org.mpris.MediaPlayer2.mixtape.instance{}", std::process::id())).await?;
    }
    let buttons = line.object_server().interface::<_, Buttons>(PLACE).await?;
    let mut covers = 0;
    loop {
        let news = std::future::poll_fn(|context| {
            let mut mail = mail.lock().unwrap_or_else(PoisonError::into_inner);
            match mail.waiting.pop_front() {
                Some(news) => Poll::Ready(news),
                None => {
                    mail.waker = Some(context.waker().clone());
                    Poll::Pending
                }
            }
        })
        .await;
        let mut now = buttons.get_mut().await;
        let had = now.song.is_some();
        let is_song = !matches!(news, News::Playing(_));
        match news {
            News::Playing(playing) => now.playing = Some(playing),
            News::Song(song, cover) => {
                now.song = Some(song);
                // Another name each time: a desktop doesn't look again at a picture that it knows.
                covers += 1;
                let old = std::mem::replace(&mut now.cover, cover.and_then(|c| keep(&c, covers)));
                old.into_iter().for_each(|o| drop(std::fs::remove_file(o)));
            }
            News::Nothing => {
                (now.song, now.playing) = (None, None);
                now.cover.take().into_iter().for_each(|o| drop(std::fs::remove_file(o)));
            }
        }
        let to = buttons.signal_emitter();
        now.playback_status_changed(to).await?;
        if is_song {
            now.metadata_changed(to).await?;
        }
        if had != now.song.is_some() {
            now.can_go_next_changed(to).await?;
            now.can_go_previous_changed(to).await?;
            now.can_play_changed(to).await?;
            now.can_pause_changed(to).await?;
        }
    }
}

/// A picture as a file, in a folder of whoever sits here that is gone after the session.
fn keep(cover: &RgbaImage, number: u32) -> Option<PathBuf> {
    let folder = std::env::var_os("XDG_RUNTIME_DIR").map_or_else(std::env::temp_dir, PathBuf::from);
    let file = folder.join(format!("mixtape-{}-{}.png", std::process::id(), number % 1000));
    cover.save_with_format(&file, image::ImageFormat::Png).ok()?;
    Some(file)
}
