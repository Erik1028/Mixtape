//! The sound output: Windows' default device. When it goes, or another becomes the default, the stream only reports
//! that; [`crate::engine`] opens it again.

use crate::feed::Feed;
use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use cpal::{BufferSize, ErrorKind, StreamConfig};
use std::sync::{Arc, Mutex};
use std::time::Duration;

/// How long Windows may take to open a device.
const PATIENCE: Duration = Duration::from_secs(4);

/// Somewhere sound can go. In the tests it is a list.
pub trait Output: Send {
    /// Find the device to use now: its sample rate.
    fn find(&mut self) -> Result<u32, String>;
    /// Start taking samples. `lost` is called when that is over.
    fn open(&mut self, feed: Arc<Mutex<Feed>>, lost: Box<dyn Fn(String) + Send>) -> Result<Box<dyn Running>, String>;
}

/// An open output; closed when dropped.
pub trait Running {}

/// The default device of the system.
#[derive(Default)]
pub struct Speakers(Option<(cpal::Device, u32, u16)>);

struct Open(#[allow(dead_code)] cpal::Stream);
impl Running for Open {}

impl Output for Speakers {
    fn find(&mut self) -> Result<u32, String> {
        self.0 = None;
        // The short way to it ends the program if the computer's own settings for sound are damaged.
        #[cfg(target_os = "linux")]
        let host = cpal::host_from_id(cpal::HostId::Alsa).map_err(|e| e.to_string())?;
        #[cfg(not(target_os = "linux"))]
        let host = cpal::default_host();
        let device = host.default_output_device().ok_or("there is no sound output")?;
        let config = device.default_output_config().map_err(|e| e.to_string())?;
        let rate = config.sample_rate();
        self.0 = Some((device, rate, config.channels()));
        Ok(rate)
    }

    fn open(&mut self, feed: Arc<Mutex<Feed>>, lost: Box<dyn Fn(String) + Send>) -> Result<Box<dyn Running>, String> {
        let (device, rate, all) = self.0.take().ok_or("there is no sound output")?;
        let lost = Arc::new(Mutex::new(lost));
        let mut why = String::new();
        // Two channels and 40 ms ahead; Windows spreads them over what the device has. Else whatever it wants.
        for (channels, buffer_size) in [(2, BufferSize::Fixed(rate / 25)), (2, BufferSize::Default), (all, BufferSize::Default)] {
            let (feed, lost) = (feed.clone(), lost.clone());
            let config = StreamConfig { channels, sample_rate: rate, buffer_size };
            let fill = move |out: &mut [f32], _: &cpal::OutputCallbackInfo| match feed.try_lock() {
                Ok(mut feed) => feed.fill(out, channels as usize, rate),
                Err(_) => out.fill(0.0),
            };
            let error = move |e: cpal::Error| {
                // These two don't end the stream.
                if !matches!(e.kind(), ErrorKind::Xrun | ErrorKind::RealtimeDenied) && let Ok(lost) = lost.lock() {
                    lost(e.to_string());
                }
            };
            match device.build_output_stream::<f32, _, _>(config, fill, error, Some(PATIENCE)).and_then(|s| s.play().map(|()| s)) {
                Ok(stream) => return Ok(Box::new(Open(stream))),
                Err(e) => why = e.to_string(),
            }
        }
        Err(why)
    }
}
