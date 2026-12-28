//! Reading about finished files and putting picture and sound together.

use std::path::Path;
use std::time::Duration;

use boncuk_core::queue::STOPPED;
use boncuk_core::session::Progress;
use boncuk_core::wav::Reader;
use objc2::rc::{Retained, autoreleasepool};
use objc2_av_foundation::*;
use objc2_avf_audio::{AVEncoderBitRateKey, AVFormatIDKey, AVNumberOfChannelsKey, AVSampleRateKey};
use objc2_core_audio_types::kAudioFormatMPEG4AAC;
use objc2_core_media::{CMFormatDescription, CMSampleBuffer, CMTime, kCMTimeZero};
use objc2_foundation::{NSArray, NSNumber};

use crate::Result;
use crate::ffi::{Shared, pcm_format, pcm_sample, settings, text, url, wait};

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Description {
    pub seconds: f64,
    pub width: u32,
    pub height: u32,
    pub frame_rate: f32,
    pub has_sound: bool,
}

pub(crate) fn asset(path: &Path) -> Retained<AVURLAsset> {
    unsafe { AVURLAsset::URLAssetWithURL_options(&url(path), None) }
}

#[allow(deprecated)] // The new calls answer later; here the file is local and we wait anyway.
pub(crate) fn tracks(asset: &AVAsset, kind: &AVMediaType) -> Retained<NSArray<AVAssetTrack>> {
    unsafe { asset.tracksWithMediaType(kind) }
}

pub(crate) fn track(asset: &AVAsset, kind: &AVMediaType) -> Option<Retained<AVAssetTrack>> {
    tracks(asset, kind).firstObject()
}

pub(crate) fn video() -> &'static AVMediaType {
    unsafe { AVMediaTypeVideo }.expect("AVFoundation is loaded")
}

pub(crate) fn sound() -> &'static AVMediaType {
    unsafe { AVMediaTypeAudio }.expect("AVFoundation is loaded")
}

#[allow(deprecated)]
pub fn describe(path: &Path) -> Result<Description> {
    if !path.exists() {
        return Err("the file is gone".into());
    }
    autoreleasepool(|_| unsafe {
        let asset = asset(path);
        let picture = track(&asset, video());
        let has_sound = track(&asset, sound()).is_some();
        if picture.is_none() && !has_sound {
            return Err("the file has no picture or sound".into());
        }
        let size = picture.as_ref().map(|t| t.naturalSize()).unwrap_or_default();
        Ok(Description {
            seconds: asset.duration().seconds(),
            width: size.width as u32,
            height: size.height as u32,
            frame_rate: picture.map_or(0.0, |t| t.nominalFrameRate()),
            has_sound,
        })
    })
}

pub(crate) fn aac(
    rate: u32,
    channels: u16,
    bits: u32,
) -> Retained<objc2_foundation::NSDictionary<objc2_foundation::NSString, objc2::runtime::AnyObject>> {
    unsafe {
        settings(&[
            (AVFormatIDKey.unwrap(), &NSNumber::new_u32(kAudioFormatMPEG4AAC)),
            (AVSampleRateKey.unwrap(), &NSNumber::new_u32(rate)),
            (AVNumberOfChannelsKey.unwrap(), &NSNumber::new_u16(channels)),
            (AVEncoderBitRateKey.unwrap(), &NSNumber::new_u32(bits)),
        ])
    }
}

/// A file being written from one or two sources at once.
pub(crate) struct Output {
    pub writer: Shared<Retained<AVAssetWriter>>,
}

impl Output {
    pub fn create(path: &Path, kind: &AVFileType) -> Result<Self> {
        let writer = unsafe { AVAssetWriter::assetWriterWithURL_fileType_error(&url(path), kind) }.map_err(|e| text(&e))?;
        Ok(Self { writer: Shared(writer) })
    }

    pub fn add(&self, input: Retained<AVAssetWriterInput>) -> Result<Shared<Retained<AVAssetWriterInput>>> {
        unsafe {
            if !self.writer.0.canAddInput(&input) {
                return Err("macOS cannot write this format".into());
            }
            self.writer.0.addInput(&input);
        }
        Ok(Shared(input))
    }

    pub fn start(&self) -> Result<()> {
        unsafe {
            if !self.writer.0.startWriting() {
                return Err(self.error());
            }
            self.writer.0.startSessionAtSourceTime(kCMTimeZero);
        }
        Ok(())
    }

    pub fn error(&self) -> String {
        unsafe { self.writer.0.error() }.map_or("writing failed".into(), |e| text(&e))
    }

    /// Feeds one input until `next` has no more. Waits when the writer is full.
    pub fn feed(&self, input: &AVAssetWriterInput, mut next: impl FnMut() -> Result<Option<SampleRef>>) -> Result<()> {
        let step = |next: &mut dyn FnMut() -> Result<Option<SampleRef>>| {
            autoreleasepool(|_| {
                while !unsafe { input.isReadyForMoreMediaData() } {
                    if unsafe { self.writer.0.status() } != AVAssetWriterStatus::Writing {
                        return Err(self.error());
                    }
                    std::thread::sleep(Duration::from_millis(2));
                }
                let Some(sample) = next()? else { return Ok(false) };
                if unsafe { input.appendSampleBuffer(sample.get()) } { Ok(true) } else { Err(self.error()) }
            })
        };
        loop {
            match step(&mut next) {
                Ok(true) => {}
                Ok(false) => {
                    unsafe { input.markAsFinished() };
                    return Ok(());
                }
                Err(e) => {
                    // The other input waits for this one, and would wait for ever.
                    unsafe { self.writer.0.cancelWriting() };
                    return Err(e);
                }
            }
        }
    }

    pub fn finish(&self) -> Result<()> {
        // The handler has no error argument, so the status is checked after it.
        wait(|done| {
            let done = done.copy();
            let handler = block2::RcBlock::new(move || done.call((std::ptr::null_mut(),)));
            unsafe { self.writer.0.finishWritingWithCompletionHandler(&handler) };
        })?;
        if unsafe { self.writer.0.status() } == AVAssetWriterStatus::Completed { Ok(()) } else { Err(self.error()) }
    }
}

/// How long a recording really is. The Mac counts only what is in the file.
pub fn length(path: &Path) -> Result<f64> {
    describe(path).map(|d| d.seconds)
}

/// Samples come from Objective-C or from Core Foundation, with different owners.
pub(crate) enum SampleRef {
    Read(Retained<CMSampleBuffer>),
    Made(objc2_core_foundation::CFRetained<CMSampleBuffer>),
}

impl SampleRef {
    pub fn get(&self) -> &CMSampleBuffer {
        match self {
            Self::Read(sample) => sample,
            Self::Made(sample) => sample,
        }
    }
}

/// Reads one track, as it is stored when `decode` is `None`.
pub(crate) struct Input {
    reader: Shared<Retained<AVAssetReader>>,
    output: Shared<Retained<AVAssetReaderOutput>>,
}

impl Input {
    pub fn open(
        asset: &AVAsset,
        track: &AVAssetTrack,
        decode: Option<&objc2_foundation::NSDictionary<objc2_foundation::NSString, objc2::runtime::AnyObject>>,
        range: Option<(f64, f64)>,
    ) -> Result<Self> {
        let output = unsafe { AVAssetReaderTrackOutput::assetReaderTrackOutputWithTrack_outputSettings(track, decode) };
        Self::read(asset, output.into_super(), range)
    }

    /// Every sound of the file as one, unpacked.
    pub fn mixed(asset: &AVAsset, channels: u16) -> Result<Self> {
        let output = unsafe {
            AVAssetReaderAudioMixOutput::assetReaderAudioMixOutputWithAudioTracks_audioSettings(
                &tracks(asset, sound()),
                Some(&crate::shrink::decoded_sound(Some(channels))),
            )
        };
        Self::read(asset, output.into_super(), None)
    }

    fn read(asset: &AVAsset, output: Retained<AVAssetReaderOutput>, range: Option<(f64, f64)>) -> Result<Self> {
        unsafe {
            let reader = AVAssetReader::assetReaderWithAsset_error(asset).map_err(|e| text(&e))?;
            output.setAlwaysCopiesSampleData(false);
            if let Some((start, length)) = range {
                let time = |s| CMTime::with_seconds(s, 60_000);
                reader.setTimeRange(objc2_core_media::CMTimeRange { start: time(start), duration: time(length) });
            }
            if !reader.canAddOutput(&output) {
                return Err("macOS cannot read this format".into());
            }
            reader.addOutput(&output);
            if !reader.startReading() {
                return Err(reader.error().map_or("reading failed".into(), |e| text(&e)));
            }
            Ok(Self { reader: Shared(reader), output: Shared(output) })
        }
    }

    pub fn next(&self) -> Result<Option<Retained<CMSampleBuffer>>> {
        unsafe {
            if let Some(sample) = self.output.0.copyNextSampleBuffer() {
                return Ok(Some(sample));
            }
            match self.reader.0.status() {
                AVAssetReaderStatus::Completed => Ok(None),
                _ => Err(self.reader.0.error().map_or("reading failed".into(), |e| text(&e))),
            }
        }
    }
}

pub(crate) fn format_hint(track: &AVAssetTrack) -> Option<Retained<CMFormatDescription>> {
    let first = unsafe { track.formatDescriptions() }.firstObject()?;
    // The array holds CMFormatDescriptions, which are Core Foundation objects.
    Some(unsafe { Retained::cast_unchecked(first) })
}

/// Copies the picture as it is and encodes the sound beside it.
/// `progress` runs from 0 to 1 and answers `false` to stop.
pub fn join(picture: Option<&Path>, mix: Option<&Path>, out: &Path, progress: &Progress) -> Result<()> {
    let tell = |done: f64| if progress(done.clamp(0.0, 1.0)) { Ok(()) } else { Err(STOPPED.to_string()) };
    let alone = picture.is_none();
    let kind = unsafe { if picture.is_some() { AVFileTypeMPEG4 } else { AVFileTypeAppleM4A } }.expect("AVFoundation is loaded");
    let output = Output::create(out, kind)?;

    let picture = match picture {
        Some(path) => {
            let asset = asset(path);
            let track = track(&asset, video()).ok_or("the recording has no picture")?;
            let hint = format_hint(&track);
            let input = output.add(unsafe {
                AVAssetWriterInput::assetWriterInputWithMediaType_outputSettings_sourceFormatHint(video(), None, hint.as_deref())
            })?;
            let seconds = unsafe { track.timeRange().duration.seconds() }.max(0.001);
            Some((Input::open(&asset, &track, None, None)?, input, seconds))
        }
        None => None,
    };
    let mix = match mix {
        Some(path) => {
            let reader = Reader::open(path).map_err(|e| e.to_string())?;
            let format = reader.format();
            let settings = aac(format.rate, format.channels, if format.channels == 1 { 160_000 } else { 256_000 });
            let input = output
                .add(unsafe { AVAssetWriterInput::assetWriterInputWithMediaType_outputSettings(sound(), Some(&settings)) })?;
            Some((reader, Shared(pcm_format(format)?), input))
        }
        None => None,
    };
    output.start()?;

    let output = &output;
    std::thread::scope(|threads| {
        let picture = picture.map(|(source, input, seconds)| {
            threads.spawn(move || {
                let input = input;
                output.feed(&input.0, || {
                    let Some(sample) = source.next()? else { return Ok(None) };
                    let time = unsafe { sample.presentation_time_stamp().seconds() };
                    if time.is_finite() {
                        tell(time / seconds)?;
                    }
                    Ok(Some(SampleRef::Read(sample)))
                })
            })
        });
        let mix = mix.map(|(mut reader, description, input)| {
            threads.spawn(move || {
                let (input, description) = (input, description);
                let (format, frames) = (reader.format(), reader.frames().max(1));
                let mut frame = 0;
                output.feed(&input.0, || {
                    let samples = reader.read(frame, 4096).map_err(|e| e.to_string())?;
                    if samples.is_empty() {
                        return Ok(None);
                    }
                    let sample = pcm_sample(&samples, &description.0, format, frame)?;
                    frame += samples.len() as u64 / format.channels as u64;
                    if alone {
                        tell(frame as f64 / frames as f64)?;
                    }
                    Ok(Some(SampleRef::Made(sample)))
                })
            })
        });
        for thread in [picture, mix].into_iter().flatten() {
            thread.join().map_err(|_| "writing failed")??;
        }
        Ok::<_, String>(())
    })?;
    output.finish()
}

fn each_sound(path: &Path, mut each: impl FnMut(&[f32], boncuk_core::wav::Format) -> Result<()>) -> Result<()> {
    let asset = asset(path);
    let track = track(&asset, sound()).ok_or("the file has no sound")?;
    let input = Input::open(&asset, &track, Some(&crate::shrink::decoded_sound(None)), None)?;
    while let Some(sample) = autoreleasepool(|_| input.next())? {
        if let Some((samples, format)) = crate::ffi::pcm_of(&sample) {
            each(&samples, format)?;
        }
    }
    Ok(())
}

/// The sound of any file, unpacked.
pub fn extract_sound(path: &Path, out: &Path) -> Result<()> {
    let mut writer = None;
    each_sound(path, |samples, format| {
        if writer.is_none() {
            writer = Some(boncuk_core::wav::Writer::create(out, format).map_err(|e| e.to_string())?);
        }
        writer.as_mut().expect("just made").write(samples).map_err(|e| e.to_string())
    })?;
    writer.ok_or("the file has no sound")?.finish().map(drop).map_err(|e| e.to_string())
}

/// `count` bars from 0 to 1 for the player.
pub fn waveform(path: &Path, count: usize) -> Result<Vec<f32>> {
    let mut bars = Vec::new();
    let mut meter = None;
    each_sound(path, |samples, format| {
        meter.get_or_insert_with(|| boncuk_core::audio::Bars::new(format)).add(samples, |bar| bars.push(bar));
        Ok(())
    })?;
    let loudest = bars.iter().fold(0.05f32, |a, b| a.max(*b));
    let part = |i: usize| i * bars.len() / count;
    Ok((0..count)
        .map(|i| bars[part(i)..part(i + 1).max(part(i) + 1).min(bars.len())].iter().fold(0.0f32, |a, b| a.max(*b)) / loudest)
        .collect())
}
