//! Opus: symphonia finds it in its file, but doesn't decode it.

use opus_pure::{MAX_PACKET_SAMPLES, OpusDecoder, OpusMSDecoder};

/// It is always decoded so, whatever it was made from.
pub const RATE: u32 = 48_000;

/// A place in it sounds right only if what comes so long before it was decoded, too.
pub const BEFORE: f64 = 0.08;

enum Decoder {
    One(Box<OpusDecoder>),
    Several(OpusMSDecoder),
}

pub struct Opus {
    decoder: Decoder,
    channels: usize,
    gain: f32,
    /// So many frames come before the song begins.
    pub ahead: usize,
    sound: Vec<f32>,
}

impl Opus {
    /// `head`: what such a file begins with.
    pub fn new(head: &[u8]) -> Result<Opus, String> {
        let known = "this kind of sound isn't known";
        let head = head.first_chunk::<19>().filter(|h| h.starts_with(b"OpusHead") && h[8] >> 4 == 0).ok_or(known)?;
        let (channels, family) = (head[9] as usize, head[18]);
        let decoder = match (channels, family) {
            (1 | 2, 0) => Decoder::One(Box::new(OpusDecoder::new(RATE as i32, channels).map_err(|e| e.to_string())?)),
            (1..=8, 1) => Decoder::Several(OpusMSDecoder::new(RATE as i32, channels, family).map_err(|e| e.to_string())?),
            _ => return Err(known.into()),
        };
        let gain = 10f32.powf(i16::from_le_bytes([head[16], head[17]]) as f32 / 256.0 / 20.0);
        Ok(Opus { decoder, channels, gain, ahead: u16::from_le_bytes([head[10], head[11]]) as usize, sound: vec![0.0; MAX_PACKET_SAMPLES * channels] })
    }

    /// From another place on.
    pub fn reset(&mut self) {
        let _ = match &mut self.decoder {
            Decoder::One(d) => d.reset_state(),
            Decoder::Several(d) => d.reset_state(),
        };
    }

    /// The samples of a packet, one channel after the other, and how many channels they are. None if it is damaged.
    pub fn decode(&mut self, packet: &[u8], samples: &mut Vec<f32>) -> Option<usize> {
        // Without anything in it something would be made up for it.
        let packet = Some(packet).filter(|p| !p.is_empty())?;
        let n = match &mut self.decoder {
            Decoder::One(d) => d.decode(packet, MAX_PACKET_SAMPLES, &mut self.sound),
            Decoder::Several(d) => d.decode(packet, MAX_PACKET_SAMPLES, &mut self.sound),
        };
        let sound = &self.sound[..n.ok()? * self.channels];
        // Their order is another one than anywhere else: the centre before the right one, the bass at the end.
        const NONE: usize = usize::MAX;
        let order: &[usize] = match self.channels {
            1 => &[0],
            2 => &[0, 1],
            3 => &[0, 2, 1],
            4 => &[0, 1, 2, 3],
            5 => &[0, 2, 1, NONE, 3, 4],
            6 => &[0, 2, 1, 5, 3, 4],
            7 => &[0, 2, 1, 6, 3, 4, 5],
            _ => &[0, 2, 1, 7, 3, 4, 5, 6],
        };
        samples.clear();
        samples.extend(sound.chunks_exact(self.channels).flat_map(|f| order.iter().map(|i| f.get(*i).map_or(0.0, |s| s * self.gain))));
        Some(order.len())
    }
}
