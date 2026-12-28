//! From raw recordings to finished sound: placing, cleaning, levelling, mixing.
//!
//! Works in blocks, so an hour of sound needs no more memory than a minute.
//! Raw files are only read. Everything here is 48 kHz.

use std::collections::VecDeque;
use std::f32::consts::PI;
use std::io;
use std::path::{Path, PathBuf};

use ebur128::{Channel, EbuR128, Mode};
use nnnoiseless::DenoiseState;

use serde::{Deserialize, Serialize};

use crate::queue::STOPPED;
use crate::settings::{Loudness, Noise};
use crate::wav::{Format, Reader, Writer};

pub const RATE: u32 = 48_000;
const BLOCK: usize = RATE as usize;
const SECOND: u64 = 1_000_000;
/// Joins are faded this long, so that a cut does not click.
const FADE: usize = 144;
/// Sample peak. Leaves room for the peaks between samples, up to about -1.5 dBTP.
const CEILING: f32 = 0.794;
/// The noise model needs some seconds to learn a room. It hears the beginning
/// twice, so that the first words are as clean as the rest.
const WARM_UP: u64 = 8 * RATE as u64;
/// Never lift a whisper, or an empty room, by more than this.
const MAX_GAIN_DB: f64 = 30.0;

/// A stretch of a raw file, placed on the timeline. Times are in microseconds.
#[derive(Clone, Debug)]
pub struct Clip {
    pub file: PathBuf,
    pub start: u64,
    pub length: u64,
    pub at: u64,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Polish {
    pub noise: Noise,
    pub loudness: Loudness,
    pub soften_plosives: bool,
}

/// Mixes the microphone and the Mac's sound into `out`. Only the microphone is
/// cleaned and levelled. `scratch` is written beside it and removed.
///
/// The result is mono when there is no Mac sound, and stereo otherwise.
///
/// `progress` runs from 0 to 1 and answers `false` to stop.
pub fn render(
    voice: &[Clip],
    mac: &[Clip],
    length: u64,
    polish: Polish,
    out: &Path,
    progress: &dyn Fn(f64) -> bool,
) -> io::Result<()> {
    let frames = to_frames(length, RATE);
    // Cleaning takes most of the time.
    let tell = |from: f64, to: f64, at: u64| {
        let done = from + (to - from) * at as f64 / frames.max(1) as f64;
        if progress(done) { Ok(()) } else { Err(io::Error::new(io::ErrorKind::Interrupted, STOPPED)) }
    };
    let scratch = out.with_extension("scratch");
    let _ = std::fs::remove_file(&scratch);

    let mut voice = Placed::open(voice, 1)?;
    let mut clean = Cleaner::new(polish);
    clean.warm_up(&voice.read(0, frames.min(WARM_UP) as usize)?);
    let mut writer = Writer::create(&scratch, Format { rate: RATE, channels: 1 })?;
    for (start, count) in blocks(frames) {
        writer.write(&clean.run(&voice.read(start, count)?))?;
        tell(0.0, 0.7, start)?;
    }
    writer.write(&clean.finish(frames as usize))?;
    writer.finish()?;

    let mut cleaned = Reader::open(&scratch)?;
    let gain = level(&mut cleaned, polish.loudness)?;
    tell(0.0, 0.85, frames)?;

    let mut mac = Placed::open(mac, 2)?;
    let channels = if mac.is_empty() { 1 } else { 2 };
    let mut limiter = Limiter::new(channels);
    let mut writer = Writer::create(out, Format { rate: RATE, channels: channels as u16 })?;
    for (start, count) in blocks(frames) {
        let voice = cleaned.read(start, count)?;
        let mixed: Vec<f32> = if channels == 1 {
            voice.iter().map(|v| v * gain).collect()
        } else {
            let mac = mac.read(start, count)?;
            mac.as_chunks::<2>().0.iter().zip(&voice).flat_map(|(m, v)| [m[0] + v * gain, m[1] + v * gain]).collect()
        };
        writer.write(&limiter.run(&mixed))?;
        tell(0.85, 1.0, start)?;
    }
    writer.write(&limiter.finish())?;
    writer.finish()?;
    std::fs::remove_file(&scratch)
}

/// The loudest sample in each waveform bar.
pub struct Bars {
    size: usize,
    filled: usize,
    peak: f32,
}

impl Bars {
    pub fn new(format: Format) -> Self {
        let size = format.rate as usize * format.channels as usize / crate::take::BARS_PER_SECOND as usize;
        Self { size, filled: 0, peak: 0.0 }
    }

    /// Calls `bar` for every bar completed by these samples.
    pub fn add(&mut self, samples: &[f32], mut bar: impl FnMut(f32)) {
        for sample in samples {
            self.peak = self.peak.max(sample.abs());
            self.filled += 1;
            if self.filled == self.size {
                bar(self.peak);
                (self.filled, self.peak) = (0, 0.0);
            }
        }
    }
}

fn to_frames(time: u64, rate: u32) -> u64 {
    time * rate as u64 / SECOND
}

fn blocks(frames: u64) -> impl Iterator<Item = (u64, usize)> {
    (0..frames).step_by(BLOCK).map(move |start| (start, (frames - start).min(BLOCK as u64) as usize))
}

/// Clips on a 48 kHz timeline, with silence between them.
struct Placed {
    clips: Vec<(Clip, Reader)>,
    channels: usize,
}

impl Placed {
    fn open(clips: &[Clip], channels: usize) -> io::Result<Self> {
        let clips = clips.iter().map(|c| Ok((c.clone(), Reader::open(&c.file)?))).collect::<io::Result<_>>()?;
        Ok(Self { clips, channels })
    }

    fn is_empty(&self) -> bool {
        self.clips.is_empty()
    }

    fn read(&mut self, start: u64, count: usize) -> io::Result<Vec<f32>> {
        let channels = self.channels;
        let mut out = vec![0.0; count * channels];
        for (clip, reader) in &mut self.clips {
            let at = to_frames(clip.at, RATE);
            // The end is computed from the timeline, so neighbours meet exactly.
            let length = to_frames(clip.at + clip.length, RATE) - at;
            let (from, to) = (start.max(at), (start + count as u64).min(at + length));
            if from >= to {
                continue;
            }
            let first = clip.start as f64 / SECOND as f64 * reader.format().rate as f64
                + (from - at) as f64 * reader.format().rate as f64 / RATE as f64;
            let part = resample(reader, first, (to - from) as usize, channels)?;
            for (i, frame) in part.chunks_exact(channels).enumerate() {
                let place = from - at + i as u64;
                let edge = place.min(length - 1 - place) as usize;
                let fade = if edge < FADE { edge as f32 / FADE as f32 } else { 1.0 };
                let o = ((from - start) as usize + i) * channels;
                for (c, sample) in frame.iter().enumerate() {
                    out[o + c] += sample * fade;
                }
            }
        }
        Ok(out)
    }
}

/// `count` frames at 48 kHz from the source frame `first`, in the wanted channels.
fn resample(reader: &mut Reader, first: f64, count: usize, channels: usize) -> io::Result<Vec<f32>> {
    const HALF: i64 = 16;
    let Format { rate, channels: from } = reader.format();
    let (step, from) = (rate as f64 / RATE as f64, from as usize);
    let start = (first.floor() as i64 - HALF).max(0);
    let end = (first + count as f64 * step).ceil() as i64 + HALF + 1;
    let raw = reader.read(start as u64, (end - start) as usize)?;

    let frames = raw.len() / from;
    let convert = |frame: &[f32], c: usize| {
        if channels == 1 { frame.iter().sum::<f32>() / from as f32 } else { frame[c.min(from - 1)] }
    };
    let mut out = Vec::with_capacity(count * channels);
    if rate == RATE {
        let skip = (first.round() as i64 - start) as usize;
        for i in skip..skip + count {
            for c in 0..channels {
                out.push(if i < frames { convert(&raw[i * from..(i + 1) * from], c) } else { 0.0 });
            }
        }
        return Ok(out);
    }
    // Windowed sinc. When going down in rate the filter also removes what cannot fit.
    let cut = (1.0 / step).min(1.0) as f32;
    for i in 0..count {
        let place = first + i as f64 * step;
        let middle = place.floor() as i64;
        let mut sum = [0.0f32; 2];
        for k in middle - HALF + 1..=middle + HALF {
            let index = k - start;
            if index < 0 || index as usize >= frames {
                continue;
            }
            let x = (place - k as f64) as f32;
            let window = 0.5 + 0.5 * (PI * x / HALF as f32).cos();
            let weight = cut * sinc(x * cut) * window;
            let frame = &raw[index as usize * from..(index as usize + 1) * from];
            for (c, sum) in sum.iter_mut().enumerate().take(channels) {
                *sum += convert(frame, c) * weight;
            }
        }
        out.extend(&sum[..channels]);
    }
    Ok(out)
}

fn sinc(x: f32) -> f32 {
    if x.abs() < 1e-6 { 1.0 } else { (PI * x).sin() / (PI * x) }
}

/// Softer plosives, then less noise.
struct Cleaner {
    plosives: Option<Plosives>,
    noise: Option<(Box<DenoiseState<'static>>, f32)>,
    waiting: Vec<f32>,
    previous: Vec<f32>,
    frames_in: usize,
    frames_out: usize,
}

impl Cleaner {
    fn new(polish: Polish) -> Self {
        let mix = match polish.noise {
            Noise::Off => 0.0,
            Noise::Light => 0.5,
            Noise::Medium => 0.75,
            Noise::Strong => 0.9,
            Noise::VeryStrong => 1.0,
        };
        Self {
            plosives: polish.soften_plosives.then(Plosives::default),
            noise: (mix > 0.0).then(|| (DenoiseState::new(), mix)),
            waiting: Vec::new(),
            previous: vec![0.0; DenoiseState::FRAME_SIZE],
            frames_in: 0,
            frames_out: 0,
        }
    }

    fn warm_up(&mut self, samples: &[f32]) {
        self.run(samples);
        self.waiting.clear();
        (self.frames_in, self.frames_out) = (0, 0);
    }

    fn run(&mut self, samples: &[f32]) -> Vec<f32> {
        let mut samples = samples.to_vec();
        if let Some(plosives) = &mut self.plosives {
            plosives.run(&mut samples);
        }
        let Some((state, mix)) = &mut self.noise else {
            self.frames_out += samples.len();
            return samples;
        };
        self.waiting.extend(samples);
        let mut out = Vec::with_capacity(self.waiting.len());
        let mut cleaned = [0.0; DenoiseState::FRAME_SIZE];
        let whole = self.waiting.len() / DenoiseState::FRAME_SIZE * DenoiseState::FRAME_SIZE;
        for frame in self.waiting[..whole].as_chunks::<{ DenoiseState::FRAME_SIZE }>().0 {
            // The model expects 16-bit values. Its answer is one frame late, so it
            // is mixed with the frame before, and the first answer is dropped.
            let loud: Vec<f32> = frame.iter().map(|s| s * 32767.0).collect();
            state.process_frame(&mut cleaned, &loud);
            if self.frames_in > 0 {
                out.extend(cleaned.iter().zip(&self.previous).map(|(c, raw)| c / 32767.0 * *mix + raw * (1.0 - *mix)));
            }
            self.previous.copy_from_slice(frame);
            self.frames_in += 1;
        }
        self.waiting.drain(..whole);
        self.frames_out += out.len();
        out
    }

    /// The rest, so that exactly `total` samples have come out.
    fn finish(&mut self, total: usize) -> Vec<f32> {
        let mut out = Vec::new();
        while self.frames_out < total {
            // Plosives already ran on everything that is waiting.
            self.plosives = None;
            out.extend(self.run(&[0.0; DenoiseState::FRAME_SIZE]));
        }
        out.truncate(out.len() - (self.frames_out - total));
        out
    }
}

/// Turns down the low end only while a burst of air hits the microphone.
struct Plosives {
    low: [f32; 2],
    burst: f32,
    usual: f32,
}

impl Default for Plosives {
    fn default() -> Self {
        Self { low: [0.0; 2], burst: 0.0, usual: 0.01 }
    }
}

impl Plosives {
    fn run(&mut self, samples: &mut [f32]) {
        let coefficient = |hz: f32| 1.0 - (-2.0 * PI * hz / RATE as f32).exp();
        let (split, fast, slow, release) = (coefficient(130.0), coefficient(60.0), coefficient(0.5), coefficient(8.0));
        for sample in samples {
            self.low[0] += split * (*sample - self.low[0]);
            self.low[1] += split * (self.low[0] - self.low[1]);
            let low = self.low[1];
            let size = low.abs();
            self.burst += if size > self.burst { fast } else { release } * (size - self.burst);
            // What is normal for this voice changes slowly and ignores the bursts.
            self.usual += slow * (size.min(self.usual * 4.0 + 1e-4) - self.usual);
            let limit = (self.usual * 5.0).max(0.02);
            if self.burst > limit {
                *sample -= low * (1.0 - limit / self.burst);
            }
        }
    }
}

/// The gain that brings the voice to the asked loudness, after limiting.
fn level(voice: &mut Reader, loudness: Loudness) -> io::Result<f32> {
    let target = match loudness {
        Loudness::Youtube => -14.0,
        Loudness::Narration => -16.0,
        Loudness::Untouched => return Ok(1.0),
    };
    let Some(before) = measure(voice, None)? else { return Ok(1.0) };
    let mut gain = target - before;
    // Limiting takes some loudness away. Measure what is left and give it back.
    if let Some(after) = measure(voice, Some(to_factor(gain)))? {
        gain += (target - after).clamp(0.0, 4.0);
    }
    Ok(to_factor(gain.min(MAX_GAIN_DB)))
}

fn to_factor(db: f64) -> f32 {
    10f64.powf(db / 20.0) as f32
}

/// Integrated loudness, as heard from two speakers. `None` for silence.
fn measure(voice: &mut Reader, limited: Option<f32>) -> io::Result<Option<f64>> {
    let mut meter = EbuR128::new(1, RATE, Mode::I).map_err(io::Error::other)?;
    meter.set_channel(0, Channel::DualMono).map_err(io::Error::other)?;
    let mut limiter = Limiter::new(1);
    for (start, count) in blocks(voice.frames()) {
        let mut block = voice.read(start, count)?;
        if let Some(gain) = limited {
            block.iter_mut().for_each(|s| *s *= gain);
            block = limiter.run(&block);
        }
        meter.add_frames_f32(&block).map_err(io::Error::other)?;
    }
    let loudness = meter.loudness_global().map_err(io::Error::other)?;
    Ok((loudness > -70.0).then_some(loudness))
}

/// Looks 5 ms ahead and turns down in time, so that nothing is clipped.
struct Limiter {
    channels: usize,
    delay: VecDeque<f32>,
    /// Gains needed by the frames in the delay, kept as a falling queue of minima.
    minima: VecDeque<(u64, f32)>,
    window: VecDeque<f32>,
    sum: f64,
    release: f32,
    frame: u64,
}

impl Limiter {
    const AHEAD: usize = 240;

    fn new(channels: usize) -> Self {
        Self {
            channels,
            delay: VecDeque::new(),
            minima: VecDeque::new(),
            window: VecDeque::from(vec![1.0; Self::AHEAD]),
            sum: Self::AHEAD as f64,
            release: 1.0,
            frame: 0,
        }
    }

    /// The first call returns fewer samples than it gets; `finish` has the rest.
    fn run(&mut self, samples: &[f32]) -> Vec<f32> {
        let mut out = Vec::with_capacity(samples.len());
        for frame in samples.chunks_exact(self.channels) {
            let peak = frame.iter().fold(0.0f32, |p, s| p.max(s.abs()));
            let need = if peak > CEILING { CEILING / peak } else { 1.0 };
            while self.minima.back().is_some_and(|(_, g)| *g >= need) {
                self.minima.pop_back();
            }
            self.minima.push_back((self.frame, need));
            while self.minima.front().is_some_and(|(f, _)| f + Self::AHEAD as u64 <= self.frame) {
                self.minima.pop_front();
            }
            // Drops at once, comes back over about 100 ms, then smoothed over the look-ahead.
            let lowest = self.minima.front().map_or(1.0, |(_, g)| *g);
            self.release = lowest.min(self.release + (1.0 - self.release) * 0.0002);
            self.sum += (self.release - self.window.pop_front().unwrap_or(1.0)) as f64;
            self.window.push_back(self.release);

            self.delay.extend(frame);
            self.frame += 1;
            if self.frame >= Self::AHEAD as u64 {
                let gain = (self.sum / Self::AHEAD as f64) as f32;
                out.extend(self.delay.drain(..self.channels).map(|s| (s * gain).clamp(-CEILING, CEILING)));
            }
        }
        out
    }

    fn finish(&mut self) -> Vec<f32> {
        let missing = (self.delay.len() / self.channels).min(Self::AHEAD);
        let rest = self.delay.len();
        let mut out = self.run(&vec![0.0; (missing + Self::AHEAD) * self.channels]);
        out.truncate(rest);
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const OFF: Polish = Polish { noise: Noise::Off, loudness: Loudness::Untouched, soften_plosives: false };

    struct Folder(tempfile::TempDir);
    impl Folder {
        fn new() -> Self {
            Self(tempfile::tempdir().unwrap())
        }
        fn path(&self, name: &str) -> PathBuf {
            self.0.path().join(name)
        }
        fn save(&self, name: &str, rate: u32, channels: u16, samples: &[f32]) -> Clip {
            let mut writer = Writer::create(&self.path(name), Format { rate, channels }).unwrap();
            writer.write(samples).unwrap();
            let frames = writer.finish().unwrap();
            Clip { file: self.path(name), start: 0, length: frames * SECOND / rate as u64, at: 0 }
        }
        fn render(&self, voice: &[Clip], mac: &[Clip], length: u64, polish: Polish) -> Vec<f32> {
            let out = self.path("out.wav");
            let _ = std::fs::remove_file(&out);
            render(voice, mac, length, polish, &out, &|_| true).unwrap();
            let mut reader = Reader::open(&out).unwrap();
            assert_eq!(reader.frames(), to_frames(length, RATE), "length is exact");
            reader.read(0, usize::MAX >> 1).unwrap()
        }
    }

    fn tone(hz: f32, rate: u32, seconds: f32, size: f32) -> Vec<f32> {
        (0..(rate as f32 * seconds) as usize).map(|i| (2.0 * PI * hz * i as f32 / rate as f32).sin() * size).collect()
    }

    /// Something with the shape of speech: bursts of a rich tone, with pauses.
    fn speech(seconds: f32, size: f32) -> Vec<f32> {
        (0..(RATE as f32 * seconds) as usize)
            .map(|i| {
                let t = i as f32 / RATE as f32;
                let word = (t * 2.5 * PI).sin().max(0.0);
                let voice: f32 = (1..12).map(|h| (2.0 * PI * 140.0 * h as f32 * t).sin() / h as f32).sum();
                voice * word * size
            })
            .collect()
    }

    fn rms(samples: &[f32]) -> f32 {
        (samples.iter().map(|s| s * s).sum::<f32>() / samples.len() as f32).sqrt()
    }

    #[test]
    fn untouched_sound_comes_out_as_it_went_in() {
        let f = Folder::new();
        let input = tone(440.0, RATE, 2.3, 0.5);
        let clip = f.save("a.wav", RATE, 1, &input);
        let out = f.render(std::slice::from_ref(&clip), &[], clip.length, OFF);
        let worst = out[FADE..out.len() - FADE].iter().zip(&input[FADE..]).fold(0.0f32, |w, (a, b)| w.max((a - b).abs()));
        assert!(worst < 1e-5, "{worst}");
    }

    #[test]
    fn other_sample_rates_keep_pitch_and_time() {
        let f = Folder::new();
        for rate in [16_000, 24_000, 44_100, 96_000] {
            let clip = f.save(&format!("{rate}.wav"), rate, 1, &tone(1000.0, rate, 1.5, 0.5));
            let out = f.render(std::slice::from_ref(&clip), &[], clip.length, OFF);
            let want = tone(1000.0, RATE, 1.5, 0.5);
            let error: Vec<f32> = out[1000..70_000].iter().zip(&want[1000..70_000]).map(|(a, b)| a - b).collect();
            assert!(rms(&error) < 0.005, "{rate}: {}", rms(&error));
        }
    }

    #[test]
    fn clips_land_in_their_place_and_joins_do_not_click() {
        let f = Folder::new();
        let a = f.save("a.wav", RATE, 1, &vec![0.5; 48_000]);
        let late = Clip { at: 1_500_000, ..a.clone() };
        let out = f.render(&[a, late], &[], 2_500_000, OFF);
        assert_eq!((out[24_000], out[60_000], out[96_000]), (0.5, 0.0, 0.5));
        let jump = out.windows(2).fold(0.0f32, |w, p| w.max((p[1] - p[0]).abs()));
        assert!(jump < 0.01, "{jump}");
    }

    #[test]
    fn the_mac_is_never_cleaned() {
        let f = Folder::new();
        // Hiss that noise removal would take away from a voice.
        let mut seed = 1u32;
        let hiss: Vec<f32> = (0..48_000 * 8 * 2)
            .map(|_| {
                seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
                (seed >> 16) as f32 / 65_536.0 * 0.1 - 0.05
            })
            .collect();
        let mac = f.save("mac.wav", RATE, 2, &hiss);
        let strong = Polish { noise: Noise::VeryStrong, loudness: Loudness::Youtube, soften_plosives: true };
        let out = f.render(&[], std::slice::from_ref(&mac), mac.length, strong);
        assert!((rms(&out[1000..90_000]) - rms(&hiss[1000..90_000])).abs() < 1e-4);

        let mono: Vec<f32> = hiss.iter().step_by(2).copied().collect();
        let voice = f.save("mic.wav", RATE, 1, &mono);
        let quiet = f.render(std::slice::from_ref(&voice), &[], voice.length, Polish { loudness: Loudness::Untouched, ..strong });
        let seconds: Vec<f32> = quiet.chunks(48_000).map(|s| rms(s) / rms(&mono)).collect();
        assert!(seconds.iter().all(|s| *s < 0.2), "{seconds:?}");
    }

    #[test]
    fn noise_removal_does_not_shift_the_sound() {
        let f = Folder::new();
        let input = speech(3.0, 0.2);
        let clip = f.save("a.wav", RATE, 1, &input);
        // Half raw and half cleaned: a shift would show as a comb filter.
        let out = f.render(std::slice::from_ref(&clip), &[], clip.length, Polish { noise: Noise::Light, ..OFF });
        let match_at = |shift: usize| -> f32 {
            out[48_000 + shift..96_000 + shift].iter().zip(&input[48_000..96_000]).map(|(a, b)| a * b).sum()
        };
        let best = (0..1000).max_by(|a, b| match_at(*a).total_cmp(&match_at(*b))).unwrap();
        assert_eq!(best, 0);
    }

    #[test]
    fn reaches_the_level_without_clipping() {
        let f = Folder::new();
        for size in [0.02, 0.05, 0.4] {
            let clip = f.save(&format!("{size}.wav"), RATE, 1, &speech(6.0, size));
            for (loudness, target) in [(Loudness::Youtube, -14.0), (Loudness::Narration, -16.0)] {
                let out = f.render(std::slice::from_ref(&clip), &[], clip.length, Polish { loudness, ..OFF });
                let got = measure(&mut Reader::open(&f.path("out.wav")).unwrap(), None).unwrap().unwrap();
                assert!((got - target).abs() < 0.6, "{size}: {got} instead of {target}");
                assert!(out.iter().all(|s| s.abs() <= CEILING));
            }
        }
    }

    #[test]
    fn silence_stays_silent() {
        let f = Folder::new();
        let clip = f.save("a.wav", RATE, 1, &vec![0.0; 96_000]);
        let all = Polish { noise: Noise::Strong, loudness: Loudness::Youtube, soften_plosives: true };
        assert!(f.render(std::slice::from_ref(&clip), &[], clip.length, all).iter().all(|s| s.abs() < 1e-6));
    }

    #[test]
    fn plosives_get_softer_and_speech_does_not() {
        let f = Folder::new();
        let voice = speech(3.0, 0.1);
        let mut popped = voice.clone();
        for i in 0..4800 {
            let t = i as f32 / RATE as f32;
            popped[96_000 + i] += (2.0 * PI * 35.0 * t).sin() * 0.7 * (-t * 25.0).exp();
        }
        let soft = Polish { soften_plosives: true, ..OFF };
        let clip = f.save("a.wav", RATE, 1, &popped);
        let out = f.render(std::slice::from_ref(&clip), &[], clip.length, soft);
        let added = |s: &[f32]| rms(&s[96_000..100_800].iter().zip(&voice[96_000..]).map(|(a, b)| a - b).collect::<Vec<_>>());
        assert!(added(&out) < added(&popped) * 0.6, "{} of {}", added(&out), added(&popped));

        let plain = f.save("b.wav", RATE, 1, &voice);
        let out = f.render(std::slice::from_ref(&plain), &[], plain.length, soft);
        assert!((rms(&out) / rms(&voice) - 1.0).abs() < 0.05);
    }

    #[test]
    fn one_bar_for_each_twelfth_of_a_second() {
        let mut bars = Bars::new(Format { rate: 48_000, channels: 1 });
        let mut got = Vec::new();
        let mut input = vec![0.1; 4000];
        input.extend(vec![-0.7; 4000]);
        for chunk in input.chunks(333) {
            bars.add(chunk, |b| got.push(b));
        }
        assert_eq!(got, [0.1, 0.7]);
    }
}
