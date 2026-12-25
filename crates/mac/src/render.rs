//! A copy of a video or a sound with everything chosen by the person: how small, how
//! large the picture, which codec, how many frames, which sound.

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

use objc2_foundation::{NSActivityOptions, NSProcessInfo, ns_string};

use boncuk_core::library::{Media, free_path};
use boncuk_core::settings::Resolution;
use serde::{Deserialize, Serialize};

use crate::Result;
use crate::media::{aac, describe, move_file};
use crate::shrink::{Rate, Recipe, Source, Voice, write_sound, write_video};

/// Bits a second below which no picture is worth looking at.
const LEAST: f64 = 60_000.0;
/// The size that was asked for is too small for what was chosen by hand.
pub const TOO_TIGHT: &str = "the picture does not fit into this size";

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Goal {
    High,
    Balanced,
    Small,
    /// A size that the copy stays below, in MB.
    Mb100,
    Mb50,
    Mb25,
    Mb10,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Codec {
    H265,
    H264,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Sound {
    Same,
    K256,
    K128,
    K64,
    K32,
    None,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Choice {
    pub goal: Goal,
    /// `None` lets the goal decide.
    pub resolution: Option<Resolution>,
    pub codec: Codec,
    /// `None` lets the goal decide.
    pub frames: Option<u32>,
    pub sound: Sound,
}

/// What will come out.
#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Guess {
    pub bytes: u64,
    /// The size is a promise and not a guess.
    pub at_most: bool,
    pub width: usize,
    pub height: usize,
    pub frame_rate: f64,
}

#[derive(Clone, Debug)]
pub struct Plan {
    pub guess: Guess,
    recipe: Option<Recipe>,
    voice: Voice,
    /// Bytes that the copy may have.
    limit: Option<u64>,
    seconds: f64,
}

impl Goal {
    fn limit(self) -> Option<u64> {
        Some(match self {
            Self::Mb100 => 100_000_000,
            Self::Mb50 => 50_000_000,
            Self::Mb25 => 25_000_000,
            Self::Mb10 => 10_000_000,
            _ => return None,
        })
    }

    fn quality(self) -> f64 {
        match self {
            Self::Balanced => 0.5,
            Self::Small => 0.3,
            // A size is not filled up when a very good copy is smaller.
            _ => 0.7,
        }
    }
}

impl Sound {
    fn bits(self) -> Option<u32> {
        Some(match self {
            Self::K256 => 256_000,
            Self::K128 => 128_000,
            Self::K64 => 64_000,
            Self::K32 => 32_000,
            Self::Same | Self::None => return None,
        })
    }
}

/// Bits that a pixel of screen or film needs before it falls apart. With less, a smaller
/// picture looks better than a large one.
fn least(codec: Codec) -> f64 {
    match codec {
        Codec::H265 => 0.022,
        Codec::H264 => 0.036,
    }
}

/// The size of the picture and its frames. What was left open follows from `bits`, the
/// bits a second that there are for the picture.
fn shape(source: (usize, usize), rate: f64, choice: &Choice, bits: Option<f64>) -> (usize, usize, f64) {
    let size = |resolution: Resolution| {
        let (width, height) = resolution.fit(source.0 as f64, source.1 as f64);
        // The chip does not write larger pictures in the older format.
        let k = if choice.codec == Codec::H264 { (4096.0 / width.max(height)).min(1.0) } else { 1.0 };
        let even = |v: f64| (v * k / 2.0).round() as usize * 2;
        (even(width), even(height))
    };
    let sizes = match choice.resolution {
        Some(one) => vec![one],
        None if bits.is_none() => vec![Resolution::Full],
        None => vec![Resolution::Full, Resolution::P1440, Resolution::P1080, Resolution::P720],
    };
    let whole = choice.frames.map_or(rate, |f| rate.min(f as f64));
    let slow = if choice.frames.is_none() && bits.is_some() { whole.min(30.0) } else { whole };
    let fits = |(width, height): (usize, usize), frames: f64| {
        bits.is_none_or(|bits| bits / ((width * height) as f64 * frames.max(1.0)) >= least(choice.codec))
    };
    // Smooth is worth more than sharp until 1080 lines, then the other way round.
    let tries = sizes
        .iter()
        .filter(|r| **r != Resolution::P720)
        .map(|r| (size(*r), whole))
        .chain(sizes.iter().filter(|r| matches!(r, Resolution::P1080)).map(|r| (size(*r), slow)))
        .chain(sizes.iter().map(|r| (size(*r), slow)).next_back());
    let mut last = (size(sizes[0]), slow);
    for one in tries {
        last = one;
        if fits(one.0, one.1) {
            break;
        }
    }
    (last.0.0, last.0.1, last.1)
}

impl Plan {
    /// Looks at the file and, when a quality is asked for, encodes a few seconds of it.
    pub fn make(path: &Path, choice: &Choice) -> Result<Self> {
        let about = describe(path)?;
        let seconds = about.seconds.max(0.001);
        let sound_bytes = |bits: u32| (seconds * bits as f64 / 8.0) as u64;
        if Media::of(path) != Some(Media::Video) {
            let bits = choice.sound.bits().unwrap_or(128_000);
            let guess = Guess { bytes: sound_bytes(bits), at_most: false, width: 0, height: 0, frame_rate: 0.0 };
            return Ok(Self { guess, recipe: None, voice: Voice::Bits(bits), limit: None, seconds });
        }
        let source = Source::open(path)?;
        let rate = if about.frame_rate > 1.0 { about.frame_rate as f64 } else { 60.0 };
        let limit = choice.goal.limit();
        let mut voice = match (choice.sound, choice.sound.bits()) {
            (Sound::None, _) => Voice::None,
            (_, Some(bits)) => Voice::Bits(bits),
            (_, None) => Voice::Copy,
        };
        // In a small file the picture needs the room more than the sound does.
        if let (Some(limit), Voice::Copy) = (limit, voice)
            && sound_bytes(192_000) * 8 > limit
        {
            voice = Voice::Bits(if sound_bytes(64_000) * 4 > limit { 32_000 } else { 64_000 });
        }
        let spoken = match voice {
            _ if !about.has_sound => 0,
            Voice::None => 0,
            Voice::Bits(bits) => sound_bytes(bits),
            Voice::Copy => sound_bytes(192_000),
        };
        let bits = limit.map(|limit| (limit as f64 * 0.96 - spoken as f64).max(0.0) * 8.0 / seconds);
        let (width, height, frame_rate) = shape((source.width, source.height), rate, choice, bits);
        let frames = (frame_rate < rate - 0.5).then_some(frame_rate);
        let mut recipe =
            Recipe { width, height, old_codec: choice.codec == Codec::H264, rate: Rate::Quality(choice.goal.quality()), frames };
        let picture = guess_picture(path, &recipe, seconds)?;
        let mut guess = Guess { bytes: picture + spoken, at_most: false, width, height, frame_rate };
        if let (Some(limit), Some(bits)) = (limit, bits)
            && guess.bytes as f64 > limit as f64 * 0.9
        {
            // Known now, and not after an hour of writing.
            if bits < LEAST {
                return Err(TOO_TIGHT.into());
            }
            recipe.rate = Rate::Bits(bits);
            guess = Guess { bytes: limit, at_most: true, ..guess };
        }
        Ok(Self { guess, recipe: Some(recipe), voice, limit, seconds })
    }

    /// `mp4` or `m4a`.
    pub fn extension(&self) -> &'static str {
        if self.recipe.is_some() { "mp4" } else { "m4a" }
    }

    /// Writes the copy into `folder`, by way of `drafts`, which is gone afterwards.
    /// `progress` runs from 0 to 1 and answers `false` to stop.
    pub fn run(
        &self,
        path: &Path,
        drafts: &Path,
        folder: &Path,
        name: &str,
        progress: impl Fn(f64) -> bool + Sync,
    ) -> Result<PathBuf> {
        // What a crash left behind goes too.
        let _ = std::fs::remove_dir_all(drafts);
        std::fs::create_dir_all(drafts).map_err(|e| e.to_string())?;
        // macOS slows down an app without a window in front, and the Mac may fall asleep.
        let process = NSProcessInfo::processInfo();
        let awake =
            process.beginActivityWithOptions_reason(NSActivityOptions::UserInitiated, ns_string!("Writing a smaller copy"));
        let draft = drafts.join("draft").with_extension(self.extension());
        let made = self.write(path, &draft, &progress).and_then(|()| {
            let out = free_path(folder, name, self.extension());
            move_file(&draft, &out).map(|()| out)
        });
        unsafe { process.endActivity(&awake) };
        let _ = std::fs::remove_dir_all(drafts);
        made
    }

    fn write(&self, path: &Path, draft: &Path, progress: &(impl Fn(f64) -> bool + Sync)) -> Result<()> {
        let Some(mut recipe) = self.recipe else {
            let Voice::Bits(bits) = self.voice else { unreachable!("a sound always has a rate") };
            let channels = if bits < 96_000 { 1 } else { 2 };
            return write_sound(path, &aac(48_000, channels, bits), draft, progress);
        };
        // The chip keeps an average only roughly, so a copy that came out too large is
        // written again with less.
        for _ in 0..4 {
            let _ = std::fs::remove_file(draft);
            write_video(path, &recipe, self.voice, draft, progress)?;
            let bytes = std::fs::metadata(draft).map_err(|e| e.to_string())?.len();
            let Some(limit) = self.limit.filter(|limit| bytes > *limit) else { return Ok(()) };
            let now = match recipe.rate {
                Rate::Bits(bits) => bits,
                Rate::Quality(_) => bytes as f64 * 8.0 / self.seconds,
            };
            recipe.rate = Rate::Bits(now * limit as f64 / bytes as f64 * 0.94);
        }
        Err(TOO_TIGHT.into())
    }
}

/// Bytes of the picture, from seconds that are spread over the file.
fn guess_picture(path: &Path, recipe: &Recipe, seconds: f64) -> Result<u64> {
    static COUNT: AtomicU64 = AtomicU64::new(0);
    let folder =
        std::env::temp_dir().join(format!("boncuk-render-{}-{}", std::process::id(), COUNT.fetch_add(1, Ordering::Relaxed)));
    std::fs::create_dir_all(&folder).map_err(|e| e.to_string())?;
    let places = if seconds < 8.0 { vec![0.0] } else { vec![0.08, 0.3, 0.52, 0.74, 0.92] };
    let made = std::thread::scope(|threads| {
        let running: Vec<_> = places
            .iter()
            .enumerate()
            .map(|(i, place)| {
                let scratch = folder.join(format!("{i}.mp4"));
                threads.spawn(move || Source::open(path)?.try_out(seconds * place, recipe, false, &scratch))
            })
            .collect();
        running
            .into_iter()
            .map(|t| t.join().map_err(|_| "measuring failed".to_string())?.map(|r| r.0))
            .collect::<Result<Vec<_>>>()
    });
    let _ = std::fs::remove_dir_all(&folder);
    let made = made?;
    Ok((made.iter().sum::<u64>() as f64 / made.len() as f64 * seconds.max(1.0)) as u64)
}

#[cfg(test)]
mod tests {
    use super::*;

    const SCREEN: (usize, usize) = (3456, 2234);

    fn choice(codec: Codec) -> Choice {
        Choice { goal: Goal::Mb10, resolution: None, codec, frames: None, sound: Sound::Same }
    }

    #[test]
    fn without_a_size_the_picture_stays() {
        assert_eq!(shape(SCREEN, 60.0, &choice(Codec::H265), None), (3456, 2234, 60.0));
    }

    #[test]
    fn less_room_gives_a_smaller_and_then_a_slower_picture() {
        let c = choice(Codec::H265);
        assert_eq!(shape(SCREEN, 60.0, &c, Some(20e6)), (3456, 2234, 60.0));
        assert_eq!(shape(SCREEN, 60.0, &c, Some(5e6)).1, 1440);
        assert_eq!(shape(SCREEN, 60.0, &c, Some(1.3e6)).1..=1080, 1080..=1080);
        let least = shape(SCREEN, 60.0, &c, Some(1e5));
        assert_eq!((least.1, least.2), (720, 30.0));
    }

    #[test]
    fn what_was_chosen_is_kept() {
        let c = Choice { resolution: Some(Resolution::P1440), frames: Some(60), ..choice(Codec::H264) };
        let (_, height, frames) = shape(SCREEN, 120.0, &c, Some(1e5));
        assert_eq!((height, frames), (1440, 60.0));
    }

    #[test]
    fn the_older_format_has_a_largest_size() {
        let (width, _, _) = shape((5120, 2880), 60.0, &choice(Codec::H264), None);
        assert_eq!(width, 4096);
    }
}
