//! Smaller copies whose quality is measured before they are kept.

use std::cell::RefCell;
use std::path::{Path, PathBuf};

use boncuk_core::library::{Media, free_path, move_file};
use boncuk_core::ssim::{Plane, ssim};
use objc2::rc::{Retained, autoreleasepool};
use objc2::runtime::AnyObject;
use objc2_av_foundation::*;
use objc2_avf_audio::{
    AVFormatIDKey, AVLinearPCMBitDepthKey, AVLinearPCMIsBigEndianKey, AVLinearPCMIsFloatKey, AVLinearPCMIsNonInterleaved,
    AVNumberOfChannelsKey, AVSampleRateKey,
};
use objc2_core_audio_types::{kAudioFormatLinearPCM, kAudioFormatMPEG4AAC};
use objc2_core_media::{CMFormatDescription, CMSampleBuffer, CMTime, CMVideoFormatDescriptionGetDimensions};
use objc2_core_video::*;
use objc2_foundation::{NSDictionary, NSNumber, NSString};
use serde::{Deserialize, Serialize};

use crate::Result;
use crate::ffi::{Shared, settings};
use crate::media::{Input, Output, SampleRef, aac, asset, describe, format_hint, sound, track, tracks, video};
use crate::picture;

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
                let mut sizes = [None; 3];
                let mut qualities = [0.0; 3];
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

    /// Writes the smaller copy next to the others in `folder`. `None` when it would
    /// not be meaningfully smaller. `progress` runs from 0 to 1.
    pub fn run(
        &self,
        path: &Path,
        level: Level,
        folder: &Path,
        name: &str,
        progress: impl Fn(f64) + Sync,
    ) -> Result<Option<PathBuf>> {
        let index = LEVELS.iter().position(|l| *l == level).expect("listed");
        if self.sizes[index].is_none() {
            return Ok(None);
        }
        let quality = self.qualities[index];
        let media = Media::of(path).ok_or("this format is not supported")?;
        let extension = match (media, level) {
            (Media::Video, _) => "mp4",
            (Media::Sound, _) => "m4a",
            (Media::Picture, Level::Share) => "jpg",
            (Media::Picture, _) => "heic",
        };
        std::fs::create_dir_all(folder).map_err(|e| e.to_string())?;
        let out = free_path(folder, name, extension);
        // The format is recognised by the extension, so the draft keeps it.
        let draft = std::env::temp_dir().join(format!("boncuk-draft-{}.{extension}", std::process::id()));
        let _ = std::fs::remove_file(&draft);
        let made = match media {
            Media::Video => shrink_video(path, level, quality, &draft, &progress),
            Media::Sound => shrink_sound(path, level, &draft, &progress),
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

pub(crate) struct Source {
    asset: Retained<AVURLAsset>,
    track: Retained<AVAssetTrack>,
    pub width: usize,
    pub height: usize,
    pub deep: bool,
}

impl Source {
    pub fn open(path: &Path) -> Result<Self> {
        let asset = asset(path);
        let track = track(&asset, video()).ok_or("the file has no picture")?;
        let format = format_hint(&track).ok_or("the picture has no format")?;
        let size = unsafe { CMVideoFormatDescriptionGetDimensions(&format) };
        // Ten-bit and HDR pictures are read and written with ten bits.
        let deep = unsafe { format.extension(&objc2_core_foundation::CFString::from_static_str("BitsPerComponent")) }
            .and_then(|v| v.downcast::<objc2_core_foundation::CFNumber>().ok()?.as_i32())
            .is_some_and(|bits| bits > 8);
        Ok(Self { asset, track, width: size.width as usize, height: size.height as usize, deep })
    }

    fn decoded(&self) -> Retained<NSDictionary<NSString, AnyObject>> {
        let format = if self.deep {
            kCVPixelFormatType_420YpCbCr10BiPlanarVideoRange
        } else {
            kCVPixelFormatType_420YpCbCr8BiPlanarVideoRange
        };
        // The key is a CFString, which can be read as an NSString.
        let key: &NSString = unsafe { &*(kCVPixelBufferPixelFormatTypeKey as *const objc2_core_foundation::CFString).cast() };
        settings(&[(key, &NSNumber::new_u32(format))])
    }

    /// Bytes of picture data in each second of the file.
    fn weight(&self) -> Result<Vec<u64>> {
        let input = Input::open(&self.asset, &self.track, None, None)?;
        let mut seconds = Vec::new();
        while let Some(sample) = autoreleasepool(|_| input.next())? {
            let time = unsafe { sample.presentation_time_stamp().seconds() };
            if time.is_finite() {
                let second = time.max(0.0) as usize;
                seconds.resize(seconds.len().max(second + 1), 0);
                seconds[second] += unsafe { sample.total_sample_size() } as u64;
            }
        }
        Ok(seconds)
    }

    fn recipe(&self, level: Level, quality: f64) -> Recipe {
        let (scale, frames) = if level == Level::Share { (0.75, Some(30.0)) } else { (1.0, None) };
        let even = |v: usize| (v as f64 * scale / 2.0).round() as usize * 2;
        Recipe { width: even(self.width), height: even(self.height), old_codec: false, rate: Rate::Quality(quality), frames }
    }

    fn encoder(&self, recipe: &Recipe) -> Retained<AVAssetWriterInput> {
        unsafe {
            let codec: &AnyObject = if recipe.old_codec { AVVideoCodecTypeH264.unwrap() } else { AVVideoCodecTypeHEVC.unwrap() };
            let rate = match recipe.rate {
                Rate::Quality(quality) => (AVVideoQualityKey.unwrap(), NSNumber::new_f64(quality)),
                Rate::Bits(bits) => (AVVideoAverageBitRateKey.unwrap(), NSNumber::new_f64(bits.round())),
            };
            let compression =
                settings(&[(rate.0, &rate.1), (AVVideoMaxKeyFrameIntervalDurationKey.unwrap(), &NSNumber::new_f64(4.0))]);
            let (width, height) = (NSNumber::new_usize(recipe.width), NSNumber::new_usize(recipe.height));
            // Eight bits are too few for HDR, and players without HDR show it pale. So the
            // older format gets ordinary colours, and macOS converts the picture to them.
            let colors = settings(&[
                (AVVideoColorPrimariesKey.unwrap(), AVVideoColorPrimaries_ITU_R_709_2.unwrap()),
                (AVVideoTransferFunctionKey.unwrap(), AVVideoTransferFunction_ITU_R_709_2.unwrap()),
                (AVVideoYCbCrMatrixKey.unwrap(), AVVideoYCbCrMatrix_ITU_R_709_2.unwrap()),
            ]);
            let mut wanted: Vec<(&NSString, &AnyObject)> = vec![
                (AVVideoCodecKey.unwrap(), codec),
                (AVVideoWidthKey.unwrap(), &width),
                (AVVideoHeightKey.unwrap(), &height),
                (AVVideoCompressionPropertiesKey.unwrap(), &compression),
            ];
            if recipe.old_codec && self.deep {
                wanted.push((AVVideoColorPropertiesKey.unwrap(), &colors));
            }
            let input = AVAssetWriterInput::assetWriterInputWithMediaType_outputSettings(video(), Some(&settings(&wanted)));
            input.setTransform(self.track.preferredTransform());
            input
        }
    }

    /// Encodes one second into `scratch`. Returns its size and, when the size of the
    /// picture allows it, the similarity of its worst frame.
    pub fn try_out(&self, start: f64, recipe: &Recipe, look: bool, scratch: &Path) -> Result<(u64, f64)> {
        let _ = std::fs::remove_file(scratch);
        let output = Output::create(scratch, unsafe { AVFileTypeMPEG4 }.unwrap())?;
        let encoder = output.add(self.encoder(recipe))?;
        let input = Input::open(&self.asset, &self.track, Some(&self.decoded()), Some((start, 1.0)))?;
        output.start_at(start)?;
        let mut pace = Pace::new(recipe.frames);
        output.feed(&encoder.0, || pace.next(&input))?;
        output.finish()?;
        let small = Source::open(scratch)?;
        // A sample starts with a whole picture. The full copy has one only every
        // four seconds, so most of it does not count in the estimate.
        let first = Input::open(&small.asset, &small.track, None, None)?.next()?;
        let first = first.map_or(0, |s| unsafe { s.total_sample_size() } as u64);
        let bytes = small.weight()?.iter().sum::<u64>() - first * 3 / 4;
        if !look {
            return Ok((bytes, 1.0));
        }
        let before = Input::open(&self.asset, &self.track, Some(&self.decoded()), Some((start, 1.0)))?;
        let after = Input::open(&small.asset, &small.track, Some(&self.decoded()), None)?;
        let mut worst = 1.0f64;
        let mut index = 0;
        while let (Some(a), Some(b)) = (before.next()?, after.next()?) {
            // Every fourth frame is enough to find the worst part.
            if index % 4 == 0 {
                worst = worst.min(compare(&a, &b)?);
            }
            index += 1;
        }
        Ok((bytes, worst))
    }
}

fn plan_video(path: &Path) -> Result<([Option<u64>; 3], [f64; 3])> {
    let source = Source::open(path)?;
    let weight = source.weight()?;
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
    // The samples run side by side; the encoder has room for them.
    let measure = |level: Level, quality: f64| -> Result<(u64, f64)> {
        if level != Level::Share
            && let Some((_, bytes, worst)) = tried.borrow().iter().find(|t| t.0 == quality)
        {
            return Ok((*bytes, *worst));
        }
        let results = std::thread::scope(|threads| {
            let running: Vec<_> = busiest
                .iter()
                .map(|second| {
                    let scratch = folder.join(format!("{second}.mp4"));
                    threads.spawn(move || {
                        let source = Source::open(path)?;
                        source.try_out(*second as f64, &source.recipe(level, quality), level != Level::Share, &scratch)
                    })
                })
                .collect();
            running.into_iter().map(|t| t.join().map_err(|_| "measuring failed".to_string())?).collect::<Result<Vec<_>>>()
        })?;
        let bytes = results.iter().map(|r| r.0).sum();
        let worst = results.iter().fold(1.0, |w: f64, r| w.min(r.1));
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

/// Leaves out frames above so many a second.
struct Pace {
    next: Option<f64>,
    most: Option<f64>,
}

impl Pace {
    fn new(most: Option<f64>) -> Self {
        Self { next: None, most }
    }

    fn next(&mut self, input: &Input) -> Result<Option<SampleRef>> {
        while let Some(sample) = input.next()? {
            // Marks without a picture come at the edges of a range.
            if unsafe { sample.image_buffer() }.is_none() {
                continue;
            }
            let time = unsafe { sample.presentation_time_stamp().seconds() };
            if let Some(most) = self.most {
                if self.next.is_some_and(|next| time < next - 0.004) {
                    continue;
                }
                self.next = Some(self.next.unwrap_or(time).max(time - 1.0 / most) + 1.0 / most);
            }
            return Ok(Some(SampleRef::Read(sample)));
        }
        Ok(None)
    }
}

fn shrink_video(path: &Path, level: Level, quality: f64, out: &Path, progress: &(impl Fn(f64) + Sync)) -> Result<()> {
    let recipe = Source::open(path)?.recipe(level, quality);
    write_video(path, &recipe, Voice::Copy, out, &|done| {
        progress(done);
        true
    })
}

/// The sounds of a video on their way into its copy.
fn voices(asset: &AVAsset, voice: Voice, output: &Output) -> Result<Vec<(Input, Shared<Retained<AVAssetWriterInput>>)>> {
    let all: Vec<_> = tracks(asset, sound()).iter().collect();
    if all.is_empty() || voice == Voice::None {
        return Ok(Vec::new());
    }
    let hints: Vec<_> = all.iter().map(|t| format_hint(t)).collect();
    let is_aac = |hint: &Option<_>| {
        hint.as_ref().is_some_and(|h: &Retained<CMFormatDescription>| unsafe { h.media_sub_type() } == kAudioFormatMPEG4AAC)
    };
    if voice == Voice::Copy && hints.iter().all(is_aac) {
        let copy = |(track, hint): (&Retained<AVAssetTrack>, &Option<Retained<CMFormatDescription>>)| {
            let input = unsafe {
                AVAssetWriterInput::assetWriterInputWithMediaType_outputSettings_sourceFormatHint(sound(), None, hint.as_deref())
            };
            Ok((Input::open(asset, track, None, None)?, output.add(input)?))
        };
        return all.iter().zip(&hints).map(copy).collect();
    }
    let bits = if let Voice::Bits(bits) = voice { bits } else { 192_000 };
    let channels = if bits < 96_000 { 1 } else { 2 };
    let input =
        unsafe { AVAssetWriterInput::assetWriterInputWithMediaType_outputSettings(sound(), Some(&aac(48_000, channels, bits))) };
    Ok(vec![(Input::mixed(asset, channels)?, output.add(input)?)])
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
    let output = Output::create(out, unsafe { AVFileTypeMPEG4 }.unwrap())?;
    let picture = output.add(source.encoder(recipe))?;
    let frames = Input::open(&source.asset, &source.track, Some(&source.decoded()), None)?;
    let sounds = voices(&source.asset, voice, &output)?;
    output.start()?;
    let output = &output;
    std::thread::scope(|threads| {
        let sounds: Vec<_> = sounds
            .into_iter()
            .map(|(source, input)| {
                threads.spawn(move || {
                    let input = input;
                    output.feed(&input.0, || Ok(source.next()?.map(SampleRef::Read)))
                })
            })
            .collect();
        let mut pace = Pace::new(recipe.frames);
        output.feed(&picture.0, || {
            let sample = pace.next(&frames)?;
            if let Some(sample) = &sample {
                let done = (unsafe { sample.get().presentation_time_stamp().seconds() } / seconds).clamp(0.0, 1.0);
                if !progress(done) {
                    return Err(STOPPED.into());
                }
            }
            Ok(sample)
        })?;
        sounds.into_iter().try_for_each(|t| t.join().map_err(|_| "writing failed")?)
    })?;
    output.finish()?;
    let made = describe(out)?.seconds;
    if (made - seconds).abs() > 0.5 { Err(format!("the copy is {made:.1} s instead of {seconds:.1} s")) } else { Ok(()) }
}

fn compare(a: &CMSampleBuffer, b: &CMSampleBuffer) -> Result<f64> {
    let (Some(a), Some(b)) = (unsafe { a.image_buffer() }, unsafe { b.image_buffer() }) else { return Ok(1.0) };
    let a = Brightness::read(&a);
    let b = Brightness::read(&b);
    if (a.width, a.height) != (b.width, b.height) {
        return Err("the copy has another size".into());
    }
    Ok(ssim(a.plane(), b.plane()))
}

struct Brightness {
    bytes: Vec<u8>,
    width: usize,
    height: usize,
}

impl Brightness {
    fn read(image: &CVPixelBuffer) -> Self {
        unsafe {
            CVPixelBufferLockBaseAddress(image, CVPixelBufferLockFlags::ReadOnly);
            let (width, height) = (CVPixelBufferGetWidthOfPlane(image, 0), CVPixelBufferGetHeightOfPlane(image, 0));
            let stride = CVPixelBufferGetBytesPerRowOfPlane(image, 0);
            let base = CVPixelBufferGetBaseAddressOfPlane(image, 0).cast::<u8>();
            let deep = CVPixelBufferGetPixelFormatType(image) == kCVPixelFormatType_420YpCbCr10BiPlanarVideoRange;
            let mut bytes = Vec::with_capacity(width * height);
            for y in 0..height {
                let row = std::slice::from_raw_parts(base.add(y * stride), if deep { width * 2 } else { width });
                // The high byte of a ten-bit value is enough to compare.
                if deep { bytes.extend(row.iter().skip(1).step_by(2)) } else { bytes.extend(row) }
            }
            CVPixelBufferUnlockBaseAddress(image, CVPixelBufferLockFlags::ReadOnly);
            Self { bytes, width, height }
        }
    }

    fn plane(&self) -> Plane<'_> {
        Plane { bytes: &self.bytes, width: self.width, height: self.height, stride: self.width }
    }
}

// Sound

fn bit_rate(level: Level) -> u32 {
    match level {
        Level::Same => 96_000,
        Level::Close => 64_000,
        Level::Share => 40_000,
    }
}

/// Unpacked samples, as the file has them or with so many channels at 48 kHz.
pub(crate) fn decoded_sound(channels: Option<u16>) -> Retained<NSDictionary<NSString, AnyObject>> {
    let (format, bits) = (NSNumber::new_u32(kAudioFormatLinearPCM), NSNumber::new_u32(32));
    let (yes, no) = (NSNumber::new_bool(true), NSNumber::new_bool(false));
    let (rate, count) = (NSNumber::new_u32(48_000), channels.map(NSNumber::new_u16));
    unsafe {
        let mut wanted: Vec<(&NSString, &AnyObject)> = vec![
            (AVFormatIDKey.unwrap(), &format),
            (AVLinearPCMBitDepthKey.unwrap(), &bits),
            (AVLinearPCMIsFloatKey.unwrap(), &yes),
            // Without this an AIFF file keeps its own order, and turns into noise.
            (AVLinearPCMIsBigEndianKey.unwrap(), &no),
            (AVLinearPCMIsNonInterleaved.unwrap(), &no),
        ];
        if let Some(count) = &count {
            wanted.extend([(AVSampleRateKey.unwrap(), &*rate as &AnyObject), (AVNumberOfChannelsKey.unwrap(), count)]);
        }
        settings(&wanted)
    }
}

fn shrink_sound(path: &Path, level: Level, out: &Path, progress: &impl Fn(f64)) -> Result<()> {
    // One channel at this rate is as good as two at half of it, and speech is one.
    let rate = if level == Level::Share { 24_000 } else { 48_000 };
    write_sound(path, &aac(rate, 1, bit_rate(level)), out, &|done| {
        progress(done);
        true
    })
}

pub(crate) fn write_sound(
    path: &Path,
    format: &NSDictionary<NSString, AnyObject>,
    out: &Path,
    progress: &impl Fn(f64) -> bool,
) -> Result<()> {
    let seconds = describe(path)?.seconds.max(0.001);
    let asset = asset(path);
    let track = track(&asset, sound()).ok_or("the file has no sound")?;
    let output = Output::create(out, unsafe { AVFileTypeAppleM4A }.unwrap())?;
    let input = output.add(unsafe { AVAssetWriterInput::assetWriterInputWithMediaType_outputSettings(sound(), Some(format)) })?;
    let source = Input::open(&asset, &track, Some(&decoded_sound(None)), None)?;
    output.start()?;
    output.feed(&input.0, || {
        let sample = source.next()?;
        if let Some(sample) = &sample {
            let done = (unsafe { sample.presentation_time_stamp().seconds() } / seconds).clamp(0.0, 1.0);
            if !progress(done) {
                return Err(STOPPED.into());
            }
        }
        Ok(sample.map(SampleRef::Read))
    })?;
    output.finish()
}

// Pictures

fn shrink_picture(path: &Path, level: Level) -> Result<Option<(f64, Vec<u8>)>> {
    let image = picture::load(path, (level == Level::Share).then_some(2048))?;
    if level == Level::Share {
        return Ok(Some((0.6, picture::encode(&image, "public.jpeg", 0.6)?)));
    }
    let before = picture::brightness(&image);
    let same = |after: (Vec<u8>, usize, usize)| {
        let plane = |b: &(Vec<u8>, usize, usize)| (b.1, b.2, b.1);
        let (width, height, stride) = plane(&before);
        if plane(&after) != (width, height, stride) {
            return 0.0;
        }
        ssim(Plane { bytes: &before.0, width, height, stride }, Plane { bytes: &after.0, width, height, stride })
    };
    for quality in QUALITIES {
        let data = picture::encode(&image, "public.heic", quality)?;
        let decoded = picture::decode(&data)?;
        if same(picture::brightness(&decoded)) >= target(level) {
            return Ok(Some((quality, data)));
        }
    }
    Ok(None)
}

impl Output {
    fn start_at(&self, seconds: f64) -> Result<()> {
        unsafe {
            if !self.writer.0.startWriting() {
                return Err(self.error());
            }
            self.writer.0.startSessionAtSourceTime(CMTime::with_seconds(seconds, 60_000));
        }
        Ok(())
    }
}
