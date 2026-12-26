//! A copy of a video or a sound with everything chosen by the person: how small, how
//! large the picture, which codec, how many frames, which sound.

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

use boncuk_core::choice::shape;
pub use boncuk_core::choice::{Choice, Codec, Goal, Guess, LEAST, Sound, TOO_TIGHT};
use boncuk_core::library::{Media, free_path, move_file};

use crate::Result;
use crate::media::{aac_bits, describe};
use crate::shrink::{Rate, Recipe, Source, Voice, can_write, write_sound, write_video};
use windows::Win32::System::Power::{ES_CONTINUOUS, ES_SYSTEM_REQUIRED, SetThreadExecutionState};

/// Windows writes H.265 only when the graphics chip can. Asked once, by trying it.
pub fn has_h265() -> bool {
    static KNOWN: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *KNOWN.get_or_init(|| can_write(false))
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

impl Plan {
    /// Looks at the file and, when a quality is asked for, encodes a few seconds of it.
    pub fn make(path: &Path, choice: &Choice) -> Result<Self> {
        let about = describe(path)?;
        let seconds = about.seconds.max(0.001);
        let sound_bytes = |bits: u32| (seconds * bits as f64 / 8.0) as u64;
        if Media::of(path) != Some(Media::Video) {
            let bits = aac_bits(choice.sound.bits().unwrap_or(128_000));
            let guess = Guess { bytes: sound_bytes(bits), at_most: false, width: 0, height: 0, frame_rate: 0.0 };
            return Ok(Self { guess, recipe: None, voice: Voice::Bits(bits), limit: None, seconds });
        }
        let source = Source::open(path)?;
        let rate = if about.frame_rate > 1.0 { about.frame_rate as f64 } else { 60.0 };
        let limit = choice.goal.limit();
        let mut voice = match (choice.sound, choice.sound.bits()) {
            (Sound::None, _) => Voice::None,
            (_, Some(bits)) => Voice::Bits(aac_bits(bits)),
            (_, None) => Voice::Copy,
        };
        // In a small file the picture needs the room more than the sound does.
        if let (Some(limit), Voice::Copy) = (limit, voice)
            && sound_bytes(192_000) * 8 > limit
        {
            voice = Voice::Bits(aac_bits(0));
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
            Recipe { width, height, old_codec: choice.codec == Codec::H264 || !has_h265(), rate: Rate::Quality(choice.goal.quality()), frames };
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
        // The computer must not fall asleep over it.
        let awake = Awake::new();
        let draft = drafts.join("draft").with_extension(self.extension());
        let made = self.write(path, &draft, &progress).and_then(|()| {
            let out = free_path(folder, name, self.extension());
            move_file(&draft, &out).map(|()| out)
        });
        drop(awake);
        let _ = std::fs::remove_dir_all(drafts);
        made
    }

    fn write(&self, path: &Path, draft: &Path, progress: &(impl Fn(f64) -> bool + Sync)) -> Result<()> {
        let Some(mut recipe) = self.recipe else {
            let Voice::Bits(bits) = self.voice else { unreachable!("a sound always has a rate") };
            return write_sound(path, bits, draft, progress);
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

/// Keeps the computer awake while it lives.
struct Awake;

impl Awake {
    fn new() -> Self {
        unsafe { SetThreadExecutionState(ES_CONTINUOUS | ES_SYSTEM_REQUIRED) };
        Self
    }
}

impl Drop for Awake {
    fn drop(&mut self) {
        unsafe { SetThreadExecutionState(ES_CONTINUOUS) };
    }
}
