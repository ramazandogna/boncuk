//! Smaller copies whose quality is measured before they are kept.

use std::cell::RefCell;
use std::path::{Path, PathBuf};

use boncuk_core::library::{Media, free_path, move_file};
use boncuk_core::ssim::{Plane, ssim};
use serde::{Deserialize, Serialize};
use windows::Win32::Media::MediaFoundation::*;

use crate::gpu::Gpu;
use crate::media::*;
use crate::picture::{self, Kind};
use crate::win::text;
use crate::Result;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Level {
    /// Looks or sounds the same.
    Same,
    /// Very close.
    Close,
    /// For sharing. The only one that may scale down.
    Share,
}

const LEVELS: [Level; 3] = [Level::Same, Level::Close, Level::Share];
const QUALITIES: [f64; 7] = [0.3, 0.4, 0.5, 0.6, 0.7, 0.8, 0.9];
/// A copy must be at least this much smaller to be worth a second file.
const WORTH_IT: f64 = 0.9;
const SAMPLES: usize = 3;
/// What a writer that was told to stop answers.
pub const STOPPED: &str = "stopped";

fn target(level: Level) -> f64 {
    match level {
        Level::Same => 0.995,
        Level::Close => 0.99,
        Level::Share => 0.0,
    }
}

/// What was learned about a file: a quality and an expected size for each level.
#[derive(Clone, Debug, Serialize)]
pub struct Plan {
    pub bytes: u64,
    /// `None` when no quality that was tried meets the level.
    pub sizes: [Option<u64>; 3],
    #[serde(skip)]
    qualities: [f64; 3],
}

impl Plan {
    /// Encodes short samples of the file until each level meets its target.
    pub fn make(path: &Path) -> Result<Self> {
        let bytes = std::fs::metadata(path).map_err(|e| e.to_string())?.len();
        let (sizes, qualities) = match Media::of(path).ok_or("this format is not supported")? {
            Media::Video => plan_video(path)?,
            Media::Sound => {
                let about = describe(path)?;
                (LEVELS.map(|l| Some((about.seconds * bit_rate(l) as f64 / 8.0) as u64)), [0.0; 3])
            }
            Media::Picture => {
                let (mut sizes, mut qualities) = ([None; 3], [0.0; 3]);
                for (i, level) in LEVELS.into_iter().enumerate() {
                    if let Some((quality, data)) = shrink_picture(path, level)? {
                        (qualities[i], sizes[i]) = (quality, Some(data.len() as u64));
                    }
                }
                (sizes, qualities)
            }
        };
        // A choice that hardly saves anything is not a choice.
        let sizes = sizes.map(|size| size.filter(|s| *s < bytes / 20 * 19));
        Ok(Self { bytes, sizes, qualities })
    }

    /// Writes the smaller copy next to the others in `folder`. `None` when it would not be
    /// meaningfully smaller. `progress` runs from 0 to 1.
    pub fn run(&self, path: &Path, level: Level, folder: &Path, name: &str, progress: impl Fn(f64) + Sync) -> Result<Option<PathBuf>> {
        let index = LEVELS.iter().position(|l| *l == level).expect("listed");
        if self.sizes[index].is_none() {
            return Ok(None);
        }
        let media = Media::of(path).ok_or("this format is not supported")?;
        let extension = match media {
            Media::Video => "mp4",
            Media::Sound => "m4a",
            Media::Picture => "jpg",
        };
        std::fs::create_dir_all(folder).map_err(|e| e.to_string())?;
        let out = free_path(folder, name, extension);
        // The format is recognised by the extension, so the draft keeps it.
        let draft = std::env::temp_dir().join(format!("boncuk-draft-{}.{extension}", std::process::id()));
        let _ = std::fs::remove_file(&draft);
        let going = |done| {
            progress(done);
            true
        };
        let made = match media {
            Media::Video => Source::open(path)
                .and_then(|source| write_video(path, &source.recipe(level, self.qualities[index]), Voice::Copy, &draft, &going)),
            Media::Sound => write_sound(path, bit_rate(level), &draft, &going),
            Media::Picture => shrink_picture(path, level).and_then(|made| {
                let (_, data) = made.ok_or("this level cannot be reached")?;
                std::fs::write(&draft, data).map_err(|e| e.to_string())
            }),
        };
        let kept = made.and_then(|()| {
            let bytes = std::fs::metadata(&draft).map_err(|e| e.to_string())?.len();
            if bytes as f64 > self.bytes as f64 * WORTH_IT {
                return Ok(None);
            }
            move_file(&draft, &out)?;
            Ok(Some(out))
        });
        let _ = std::fs::remove_file(&draft);
        kept
    }
}

// Video

/// What a copy of a video is made with.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Recipe {
    pub width: usize,
    pub height: usize,
    pub old_codec: bool,
    pub rate: Rate,
    /// The most frames in a second, when it is less than the file has.
    pub frames: Option<f64>,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum Rate {
    /// From 0 to 1. The size follows from what is in the picture.
    Quality(f64),
    /// Bits a second, on average.
    Bits(f64),
}

/// What happens to the sound of a video.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum Voice {
    /// Copied as it is stored, when an mp4 can hold it.
    Copy,
    Bits(u32),
    None,
}

/// Bits a second that a picture of this kind needs, for encoders that only know rates.
pub(crate) fn usual_bits(width: usize, height: usize, frames: f64, quality: f64, old_codec: bool) -> f64 {
    let each = 0.015 + 0.11 * quality * quality;
    (width * height) as f64 * frames.clamp(10.0, 120.0) * each * if old_codec { 1.5 } else { 1.0 }
}

/// How a picture is given to the encoder and written by it.
pub(crate) struct Coding {
    pub width: u32,
    pub height: u32,
    pub frames: f64,
    pub old_codec: bool,
    pub rate: Rate,
    /// How far a player must turn it.
    pub rotation: u32,
    /// Seconds between whole pictures.
    pub whole_every: f64,
}

impl Coding {
    pub fn add_to(&self, output: &Output) -> Result<u32> {
        let written = media_type(MFMediaType_Video, if self.old_codec { MFVideoFormat_H264 } else { MFVideoFormat_HEVC })?;
        let given = media_type(MFMediaType_Video, MFVideoFormat_NV12)?;
        let (width, height) = (self.width as usize, self.height as usize);
        let bits = match self.rate {
            Rate::Bits(bits) => bits,
            Rate::Quality(quality) => usual_bits(width, height, self.frames, quality, self.old_codec),
        };
        let bits = bits.clamp(40_000.0, 400e6) as u32;
        let frames = pair((self.frames.clamp(1.0, 240.0) * 1000.0).round() as u32, 1000);
        unsafe {
            for kind in [&written, &given] {
                kind.SetUINT64(&MF_MT_FRAME_SIZE, pair(self.width, self.height)).map_err(text)?;
                kind.SetUINT64(&MF_MT_FRAME_RATE, frames).map_err(text)?;
                kind.SetUINT64(&MF_MT_PIXEL_ASPECT_RATIO, pair(1, 1)).map_err(text)?;
                kind.SetUINT32(&MF_MT_INTERLACE_MODE, MFVideoInterlace_Progressive.0 as u32).map_err(text)?;
                kind.SetUINT32(&MF_MT_VIDEO_PRIMARIES, MFVideoPrimaries_BT709.0 as u32).map_err(text)?;
                kind.SetUINT32(&MF_MT_TRANSFER_FUNCTION, MFVideoTransFunc_709.0 as u32).map_err(text)?;
                kind.SetUINT32(&MF_MT_YUV_MATRIX, MFVideoTransferMatrix_BT709.0 as u32).map_err(text)?;
                kind.SetUINT32(&MF_MT_VIDEO_NOMINAL_RANGE, MFNominalRange_16_235.0 as u32).map_err(text)?;
            }
            written.SetUINT32(&MF_MT_AVG_BITRATE, bits).map_err(text)?;
            if self.old_codec {
                written.SetUINT32(&MF_MT_MPEG2_PROFILE, eAVEncH264VProfile_High.0 as u32).map_err(text)?;
            }
            if self.rotation != 0 {
                written.SetUINT32(&MF_MT_VIDEO_ROTATION, self.rotation).map_err(text)?;
            }
            let how = attributes(4)?;
            let mode = if let Rate::Quality(_) = self.rate { eAVEncCommonRateControlMode_Quality } else { eAVEncCommonRateControlMode_UnconstrainedVBR };
            how.SetUINT32(&CODECAPI_AVEncCommonRateControlMode, mode.0 as u32).map_err(text)?;
            match self.rate {
                Rate::Quality(quality) => how.SetUINT32(&CODECAPI_AVEncCommonQuality, (quality * 100.0).round() as u32),
                Rate::Bits(_) => how.SetUINT32(&CODECAPI_AVEncCommonMeanBitRate, bits),
            }
            .map_err(text)?;
            // Frames in the order in which they are shown. With others between them, the file
            // takes a steady rate for granted, and a still screen lost up to a second.
            how.SetUINT32(&CODECAPI_AVEncMPVDefaultBPictureCount, 0).map_err(text)?;
            how.SetUINT32(&CODECAPI_AVEncMPVGOPSize, (self.frames * self.whole_every).round().max(1.0) as u32).map_err(text)?;
            // Not every chip knows each of these wishes. All of them can write with a rate.
            output.add(&written, &given, Some(&how))
        }
    }
}

pub(crate) struct Source {
    path: PathBuf,
    pub width: usize,
    pub height: usize,
    rotation: u32,
    frames: f64,
    gpu: Option<Gpu>,
}

impl Source {
    pub fn open(path: &Path) -> Result<Self> {
        let kind = Movie::open(path, VIDEO, None).map_err(|_| "the file has no picture")?.stored()?;
        let (width, height) = size(&kind)?;
        let frames = frame_rate(&kind);
        Ok(Self {
            path: path.into(),
            width: width as usize,
            height: height as usize,
            rotation: rotation(&kind),
            frames: if frames > 1.0 { frames } else { 60.0 },
            gpu: Gpu::open().ok().filter(|g| g.video),
        })
    }

    /// Bytes of picture data in each second of the file, and in its first frame.
    fn weight(&self) -> Result<(Vec<u64>, u64)> {
        let movie = Movie::open(&self.path, VIDEO, None)?;
        let (mut seconds, mut first) = (Vec::new(), None);
        while let Some((time, sample)) = movie.next()? {
            let second = time.max(0.0) as usize;
            seconds.resize(seconds.len().max(second + 1), 0);
            let bytes = unsafe { sample.GetTotalLength() }.map_err(text)? as u64;
            first.get_or_insert(bytes);
            seconds[second] += bytes;
        }
        Ok((seconds, first.unwrap_or(0)))
    }

    fn recipe(&self, level: Level, quality: f64) -> Recipe {
        let (scale, frames) = if level == Level::Share { (0.75, Some(30.0)) } else { (1.0, None) };
        let even = |v: usize| (v as f64 * scale / 2.0).round() as usize * 2;
        let old_codec = !crate::render::has_h265();
        Recipe { width: even(self.width), height: even(self.height), old_codec, rate: Rate::Quality(quality), frames }
    }

    fn coding(&self, recipe: &Recipe) -> Coding {
        Coding {
            width: recipe.width as u32,
            height: recipe.height as u32,
            frames: recipe.frames.unwrap_or(self.frames),
            old_codec: recipe.old_codec,
            rate: recipe.rate,
            rotation: self.rotation,
            whole_every: 4.0,
        }
    }

    /// The frames in the size of the copy. The chip helps when it can.
    fn frames(&self, width: usize, height: usize) -> Result<Movie> {
        let open = |gpu: Option<&Gpu>| {
            let movie = Movie::open(&self.path, VIDEO, gpu)?;
            movie.unpack_picture(MFVideoFormat_NV12, width as u32, height as u32)?;
            Ok::<_, String>(movie)
        };
        match &self.gpu {
            Some(gpu) => open(Some(gpu)).or_else(|_| open(None)),
            None => open(None),
        }
    }

    /// Encodes one second into `scratch`. Returns its size and, when the size of the
    /// picture allows it, the similarity of its worst frame.
    pub fn try_out(&self, start: f64, recipe: &Recipe, look: bool, scratch: &Path) -> Result<(u64, f64)> {
        let _ = std::fs::remove_file(scratch);
        let output = Output::create(scratch, self.gpu.as_ref(), false)?;
        let track = self.coding(recipe).add_to(&output)?;
        output.start()?;
        let range = Range { movie: self.frames(recipe.width, recipe.height)?, start, end: start + 1.0 };
        range.seek()?;
        let mut pace = Pace::new(recipe.frames);
        while let Some((time, sample)) = pace.next(|| range.next())? {
            unsafe { sample.SetSampleTime(((time - start) * TICKS) as i64) }.map_err(text)?;
            output.write(track, &sample)?;
        }
        output.finish()?;
        let small = Source::open(scratch)?;
        // A sample starts with a whole picture. The full copy has one only every four
        // seconds, so most of it does not count in the estimate.
        let (weight, first) = small.weight()?;
        let bytes = weight.iter().sum::<u64>() - first * 3 / 4;
        if !look {
            return Ok((bytes, 1.0));
        }
        range.seek()?;
        let after = small.frames(recipe.width, recipe.height)?;
        let (mut worst, mut index) = (1.0f64, 0);
        let mut before = Pace::new(recipe.frames);
        while let (Some((_, a)), Some((_, b))) = (before.next(|| range.next())?, after.next()?) {
            // Every fourth frame is enough to find the worst part.
            if index % 4 == 0 {
                worst = worst.min(compare(&a, &b, recipe.width, recipe.height)?);
            }
            index += 1;
        }
        Ok((bytes, worst))
    }
}

/// A part of a movie.
struct Range {
    movie: Movie,
    start: f64,
    end: f64,
}

impl Range {
    fn seek(&self) -> Result<()> {
        self.movie.seek(self.start)
    }

    fn next(&self) -> Result<Option<(f64, IMFSample)>> {
        while let Some((time, sample)) = self.movie.next()? {
            // Reading starts at the whole picture before the place.
            if time >= self.start - 0.001 {
                return Ok((time < self.end).then_some((time.max(self.start), sample)));
            }
        }
        Ok(None)
    }
}

/// Leaves out frames above so many a second.
struct Pace {
    next: Option<f64>,
    most: Option<f64>,
}

impl Pace {
    fn new(most: Option<f64>) -> Self {
        Self { next: None, most }
    }

    fn next(&mut self, mut read: impl FnMut() -> Result<Option<(f64, IMFSample)>>) -> Result<Option<(f64, IMFSample)>> {
        while let Some((time, sample)) = read()? {
            if let Some(most) = self.most {
                if self.next.is_some_and(|next| time < next - 0.004) {
                    continue;
                }
                self.next = Some(self.next.unwrap_or(time).max(time - 1.0 / most) + 1.0 / most);
            }
            return Ok(Some((time, sample)));
        }
        Ok(None)
    }
}

fn plan_video(path: &Path) -> Result<([Option<u64>; 3], [f64; 3])> {
    let source = Source::open(path)?;
    let (weight, _) = source.weight()?;
    let picture: u64 = weight.iter().sum();
    let rest = std::fs::metadata(path).map_err(|e| e.to_string())?.len().saturating_sub(picture);
    let mut busiest: Vec<usize> = (0..weight.len()).collect();
    busiest.sort_by_key(|i| std::cmp::Reverse(weight[*i]));
    busiest.truncate(SAMPLES);
    let sampled: u64 = busiest.iter().map(|i| weight[*i]).sum();
    if sampled == 0 {
        return Err("the file has no picture".into());
    }

    let folder = std::env::temp_dir().join(format!("boncuk-shrink-{}", std::process::id()));
    std::fs::create_dir_all(&folder).map_err(|e| e.to_string())?;
    let tried: RefCell<Vec<(f64, u64, f64)>> = RefCell::default();
    // One after the other: many chips allow only a few encoders at a time.
    let measure = |level: Level, quality: f64| -> Result<(u64, f64)> {
        if level != Level::Share
            && let Some((_, bytes, worst)) = tried.borrow().iter().find(|t| t.0 == quality)
        {
            return Ok((*bytes, *worst));
        }
        let (mut bytes, mut worst) = (0, 1.0f64);
        for second in &busiest {
            let scratch = folder.join(format!("{second}.mp4"));
            let one = source.try_out(*second as f64, &source.recipe(level, quality), level != Level::Share, &scratch)?;
            bytes += one.0;
            worst = worst.min(one.1);
        }
        if level != Level::Share {
            tried.borrow_mut().push((quality, bytes, worst));
        }
        Ok((bytes, worst))
    };
    let result = (|| {
        let (mut sizes, mut qualities) = ([None; 3], [0.0; 3]);
        for (i, level) in LEVELS.into_iter().enumerate() {
            let quality = if level == Level::Share {
                0.45
            } else {
                // The lowest quality that is good enough, by halving.
                let (mut low, mut high) = (0, QUALITIES.len() - 1);
                while low < high {
                    let middle = (low + high) / 2;
                    if measure(level, QUALITIES[middle])?.1 >= target(level) { high = middle } else { low = middle + 1 }
                }
                QUALITIES[low]
            };
            let (bytes, worst) = measure(level, quality)?;
            if worst >= target(level) {
                qualities[i] = quality;
                sizes[i] = Some((picture as f64 * bytes as f64 / sampled as f64) as u64 + rest);
            }
        }
        Ok((sizes, qualities))
    })();
    let _ = std::fs::remove_dir_all(&folder);
    result
}

/// Writes the copy. It ends with an error as soon as `progress` answers `false`.
pub(crate) fn write_video(
    path: &Path,
    recipe: &Recipe,
    voice: Voice,
    out: &Path,
    progress: &(impl Fn(f64) -> bool + Sync),
) -> Result<()> {
    let source = Source::open(path)?;
    let seconds = describe(path)?.seconds.max(0.001);
    let folder = out.parent().ok_or("no folder")?;
    let output = Output::create(out, source.gpu.as_ref(), false)?;
    let picture = source.coding(recipe).add_to(&output)?;
    let frames = source.frames(recipe.width, recipe.height)?;

    enum Spoken {
        Stored(Movie, u32),
        Encoded(Unpacked, u32),
    }
    let stored = Movie::open(path, SOUND, None).ok().filter(|_| voice != Voice::None);
    let sound = match stored {
        None => None,
        Some(movie) => {
            let kind = movie.stored()?;
            let is_aac = unsafe { kind.GetGUID(&MF_MT_SUBTYPE) }.is_ok_and(|k| k == MFAudioFormat_AAC);
            if voice == Voice::Copy && is_aac {
                let track = output.copy(&kind)?;
                Some(Spoken::Stored(movie, track))
            } else {
                let bits = if let Voice::Bits(bits) = voice { bits } else { 192_000 };
                let unpacked = Unpacked::new(path, folder)?;
                let track = output.add_aac(unpacked.format()?, bits)?;
                Some(Spoken::Encoded(unpacked, track))
            }
        }
    };
    output.start()?;
    let output = &output;
    let stopped = std::sync::atomic::AtomicBool::new(false);
    let go = |_: f64| if stopped.load(std::sync::atomic::Ordering::Relaxed) { Err(STOPPED.to_string()) } else { Ok(()) };
    std::thread::scope(|threads| {
        let sound = sound.map(|sound| {
            let go = &go;
            threads.spawn(move || match sound {
                Spoken::Stored(movie, track) => copy_track(&movie, output, track, go),
                Spoken::Encoded(unpacked, track) => output.feed_sound(track, unpacked.path(), go),
            })
        });
        let mut pace = Pace::new(recipe.frames);
        let written = (|| {
            while let Some((time, sample)) = pace.next(|| frames.next())? {
                if !progress((time / seconds).clamp(0.0, 1.0)) {
                    return Err(STOPPED.to_string());
                }
                output.write(picture, &sample)?;
            }
            Ok(())
        })();
        // The sound waits for the picture inside the writer, so it must hear about the end.
        output.end(picture);
        if written.is_err() {
            stopped.store(true, std::sync::atomic::Ordering::Relaxed);
        }
        let sound = sound.map_or(Ok(()), |t| t.join().map_err(|_| "writing failed")?);
        written.and(sound)
    })?;
    output.finish()?;
    let made = describe(out)?.seconds;
    if (made - seconds).abs() > 0.5 { Err(format!("the copy is {made:.1} s instead of {seconds:.1} s")) } else { Ok(()) }
}

fn compare(a: &IMFSample, b: &IMFSample, width: usize, height: usize) -> Result<f64> {
    // The brightness comes first in these frames.
    let read = |sample| {
        let mut bytes = Vec::with_capacity(width * height);
        lines(sample, width, height, |line| bytes.extend(line)).map(|()| bytes)
    };
    let (a, b) = (read(a)?, read(b)?);
    let plane = |bytes| Plane { bytes, width, height, stride: width };
    Ok(ssim(plane(&a), plane(&b)))
}

// Sound

fn bit_rate(level: Level) -> u32 {
    match level {
        Level::Same => 192_000,
        Level::Close => 128_000,
        // The encoder of Windows writes nothing smaller.
        Level::Share => 96_000,
    }
}

pub(crate) fn write_sound(path: &Path, bits: u32, out: &Path, progress: &impl Fn(f64) -> bool) -> Result<()> {
    let sound = Unpacked::new(path, out.parent().ok_or("no folder")?)?;
    let seconds = describe(path)?.seconds.max(0.001);
    let output = Output::create(out, None, false)?;
    let track = output.add_aac(sound.format()?, bits)?;
    output.start()?;
    output.feed_sound(track, sound.path(), |time| if progress((time / seconds).min(1.0)) { Ok(()) } else { Err(STOPPED.into()) })?;
    output.finish()
}

// Pictures

fn shrink_picture(path: &Path, level: Level) -> Result<Option<(f64, Vec<u8>)>> {
    let image = picture::load(path, (level == Level::Share).then_some(2048))?;
    if level == Level::Share {
        return Ok(Some((0.6, picture::encode(&image, Kind::Jpeg(0.6))?)));
    }
    let before = picture::brightness(&image);
    let (width, height) = (image.width as usize, image.height as usize);
    for quality in QUALITIES {
        let data = picture::encode(&image, Kind::Jpeg(quality))?;
        let after = picture::brightness(&picture::decode(&data)?);
        let plane = |bytes| Plane { bytes, width, height, stride: width };
        if after.len() == before.len() && ssim(plane(&before), plane(&after)) >= target(level) {
            return Ok(Some((quality, data)));
        }
    }
    Ok(None)
}

/// Whether this computer can write such a video at all.
pub(crate) fn can_write(old_codec: bool) -> bool {
    let try_it = || -> Result<()> {
        crate::win::ready()?;
        let folder = std::env::temp_dir().join(format!("boncuk-codec-{}-{old_codec}.mp4", std::process::id()));
        let gpu = Gpu::open().ok().filter(|g| g.video);
        let made = Output::create(&folder, gpu.as_ref(), false).and_then(|output| {
            let rate = Rate::Quality(0.6);
            let coding = Coding { width: 1280, height: 720, frames: 30.0, old_codec, rate, rotation: 0, whole_every: 2.0 };
            coding.add_to(&output)?;
            output.start()
        });
        let _ = std::fs::remove_file(&folder);
        made
    };
    try_it().is_ok()
}
