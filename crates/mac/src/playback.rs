//! Plays a rendered voice take from any point.

use std::path::Path;

use objc2::AllocAnyThread;
use objc2::rc::Retained;
use objc2_avf_audio::AVAudioPlayer;

use crate::Result;
use crate::ffi::{Shared, text, url};

pub struct Playback(Shared<Retained<AVAudioPlayer>>);

impl Playback {
    pub fn start(path: &Path, at: f64) -> Result<Self> {
        unsafe {
            let player = AVAudioPlayer::initWithContentsOfURL_error(AVAudioPlayer::alloc(), &url(path)).map_err(|e| text(&e))?;
            player.setCurrentTime(at);
            if !player.play() {
                return Err("the sound cannot be played".into());
            }
            Ok(Self(Shared(player)))
        }
    }
}

impl Drop for Playback {
    fn drop(&mut self) {
        unsafe { self.0.0.stop() };
    }
}
