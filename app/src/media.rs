//! Windows' own media buttons: the keys on keyboards and headphones, and the little player beside the volume and on
//! the lock screen. They work whatever window is in front.
#![allow(unsafe_code)]

use crate::library::Track;
use image::RgbaImage;
use std::sync::Arc;
use windows::Foundation::TypedEventHandler;
use windows::Media::{
    MediaPlaybackStatus, MediaPlaybackType, SystemMediaTransportControls, SystemMediaTransportControlsButton as Button,
    SystemMediaTransportControlsButtonPressedEventArgs as Pressed,
};
use windows::Storage::Streams::{DataWriter, InMemoryRandomAccessStream, RandomAccessStreamReference};
use windows::Win32::Foundation::HWND;
use windows::Win32::System::WinRT::ISystemMediaTransportControlsInterop;
use windows::core::{HSTRING, Result, factory};

/// Two wishes, not one switch: a "play" that comes while it plays must not pause it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Wish {
    Playing(bool),
    Step(bool),
}

pub struct Media {
    controls: SystemMediaTransportControls,
    playing: Option<bool>,
}

impl Media {
    /// For the window with this handle. None if Windows has no such thing; then only the keys in the window work.
    pub fn new(window: isize, wish: impl Fn(Wish) + Send + 'static) -> Option<Media> {
        let make = || -> Result<SystemMediaTransportControls> {
            let interop = factory::<SystemMediaTransportControls, ISystemMediaTransportControlsInterop>()?;
            // SAFETY: the handle is that of a window of this thread.
            let controls: SystemMediaTransportControls = unsafe { interop.GetForWindow(HWND(window as *mut _)) }?;
            controls.SetIsPlayEnabled(true)?;
            controls.SetIsPauseEnabled(true)?;
            controls.SetIsNextEnabled(true)?;
            controls.SetIsPreviousEnabled(true)?;
            controls.ButtonPressed(&TypedEventHandler::new(move |_, pressed: windows::core::Ref<Pressed>| {
                match pressed.ok()?.Button()? {
                    Button::Play => wish(Wish::Playing(true)),
                    Button::Pause | Button::Stop => wish(Wish::Playing(false)),
                    Button::Next => wish(Wish::Step(true)),
                    Button::Previous => wish(Wish::Step(false)),
                    _ => {}
                }
                Ok(())
            }))?;
            controls.SetIsEnabled(false)?; // until there is a song
            Ok(controls)
        };
        make().ok().map(|controls| Media { controls, playing: None })
    }

    pub fn show_playing(&mut self, playing: bool) {
        if self.playing != Some(playing) {
            self.playing = Some(playing);
            let _ = self.controls.SetPlaybackStatus(if playing { MediaPlaybackStatus::Playing } else { MediaPlaybackStatus::Paused });
        }
    }

    /// Nothing is there to play.
    pub fn show_nothing(&mut self) {
        self.playing = None;
        let clear = || self.controls.DisplayUpdater()?.ClearAll();
        let _ = clear().and_then(|()| self.controls.SetIsEnabled(false));
    }

    pub fn show_song(&self, track: &Arc<Track>, cover: Option<&RgbaImage>) {
        let show = || -> Result<()> {
            self.controls.SetIsEnabled(true)?;
            let shown = self.controls.DisplayUpdater()?;
            shown.SetType(MediaPlaybackType::Music)?;
            let words = shown.MusicProperties()?;
            words.SetTitle(&HSTRING::from(&track.title))?;
            words.SetArtist(&HSTRING::from(&track.artist))?;
            words.SetAlbumTitle(&HSTRING::from(&track.album))?;
            shown.SetThumbnail(cover.and_then(|c| picture(c).ok()).as_ref())?;
            shown.Update()
        };
        let _ = show();
    }
}

fn picture(cover: &RgbaImage) -> Result<RandomAccessStreamReference> {
    let small = image::imageops::thumbnail(cover, 300, 300 * cover.height() / cover.width().max(1));
    let mut bytes = std::io::Cursor::new(vec![]);
    let _ = small.write_to(&mut bytes, image::ImageFormat::Png);
    let stream = InMemoryRandomAccessStream::new()?;
    let writer = DataWriter::CreateDataWriter(&stream)?;
    writer.WriteBytes(bytes.get_ref())?;
    writer.StoreAsync()?.join()?;
    writer.DetachStream()?;
    RandomAccessStreamReference::CreateFromStream(&stream)
}
