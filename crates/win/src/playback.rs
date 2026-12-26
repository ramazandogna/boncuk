//! Plays a rendered voice take from any point.

use std::path::Path;

use boncuk_core::wav::Reader;
use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};

use crate::Result;

/// Frames that are read from the file at once.
const PIECE: usize = 8192;

/// Dropping it ends the sound.
pub struct Playback(#[allow(dead_code)] cpal::Stream);

impl Playback {
    pub fn start(path: &Path, at: f64) -> Result<Self> {
        let mut reader = Reader::open(path).map_err(|e| e.to_string())?;
        let from = reader.format();
        let device = cpal::default_host().default_output_device().ok_or("no loudspeakers")?;
        let config = device.default_output_config().map_err(|e| e.to_string())?;
        if config.sample_format() != cpal::SampleFormat::F32 {
            return Err("the sound cannot be played".into());
        }
        let (channels, step) = (config.channels() as usize, from.rate as f64 / config.sample_rate() as f64);
        let own = from.channels as usize;
        let mut place = at.max(0.0) * from.rate as f64;
        let (mut piece, mut start) = (Vec::new(), 0u64);
        let stream = device
            .build_output_stream(
                config.into(),
                move |out: &mut [f32], _: &cpal::OutputCallbackInfo| {
                    for frame in out.chunks_exact_mut(channels) {
                        let (now, part) = (place as u64, place.fract() as f32);
                        // One frame more than now, to walk from this one to the next.
                        if now < start || (now - start) as usize * own + own * 2 > piece.len() {
                            piece = reader.read(now, PIECE).unwrap_or_default();
                            start = now;
                        }
                        let first = (now - start) as usize * own;
                        for (i, to) in frame.iter_mut().enumerate() {
                            let get = |frame: usize| piece.get(first + frame * own + i.min(own - 1)).copied().unwrap_or(0.0);
                            *to = if i < 2 { get(0) + (get(1) - get(0)) * part } else { 0.0 };
                        }
                        place += step;
                    }
                },
                |error| eprintln!("playing: {error}"),
                None,
            )
            .map_err(|e| e.to_string())?;
        stream.play().map_err(|e| e.to_string())?;
        Ok(Self(stream))
    }
}
