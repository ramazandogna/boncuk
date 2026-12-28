//! Reading about finished files and putting picture and sound together, with the parts
//! of Media Foundation that every Windows has.

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

use boncuk_core::audio::{self, Clip, Polish};
use boncuk_core::queue::STOPPED;
use boncuk_core::session::Progress;
use boncuk_core::settings::{Loudness, Noise};
use boncuk_core::wav::{Format, Reader, Writer};
use windows::Win32::Media::MediaFoundation::*;
use windows::Win32::System::Com::StructuredStorage::PROPVARIANT;
use windows::core::{GUID, Interface, PCWSTR};

use crate::gpu::Gpu;
use crate::win::{Shared, ready, text, wide_path};
use crate::Result;

pub(crate) const VIDEO: u32 = MF_SOURCE_READER_FIRST_VIDEO_STREAM.0 as u32;
pub(crate) const SOUND: u32 = MF_SOURCE_READER_FIRST_AUDIO_STREAM.0 as u32;
const ALL: u32 = MF_SOURCE_READER_ALL_STREAMS.0 as u32;
const FILE: u32 = MF_SOURCE_READER_MEDIASOURCE.0 as u32;
/// Windows counts time in tenths of a microsecond.
pub(crate) const TICKS: f64 = 1e7;
/// The encoder of Windows takes these rates, in bits a second, and no others.
const AAC: [u32; 4] = [96_000, 128_000, 160_000, 192_000];

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Description {
    pub seconds: f64,
    pub width: u32,
    pub height: u32,
    pub frame_rate: f32,
    pub has_sound: bool,
}

pub(crate) fn attributes(count: u32) -> Result<IMFAttributes> {
    let mut made = None;
    unsafe { MFCreateAttributes(&mut made, count) }.map_err(text)?;
    made.ok_or("no memory".into())
}

pub(crate) fn media_type(major: GUID, sub: GUID) -> Result<IMFMediaType> {
    unsafe {
        let kind = MFCreateMediaType().map_err(text)?;
        kind.SetGUID(&MF_MT_MAJOR_TYPE, &major).map_err(text)?;
        kind.SetGUID(&MF_MT_SUBTYPE, &sub).map_err(text)?;
        Ok(kind)
    }
}

/// Two numbers in one, as Windows keeps sizes and ratios.
pub(crate) fn pair(a: u32, b: u32) -> u64 {
    (a as u64) << 32 | b as u64
}

/// One track of a file, read from the start.
pub(crate) struct Movie {
    pub reader: Shared<IMFSourceReader>,
    stream: u32,
}

impl Movie {
    /// Opens the track as it is stored. `gpu` lets the chip unpack it.
    pub fn open(path: &Path, stream: u32, gpu: Option<&Gpu>) -> Result<Self> {
        ready()?;
        let name = wide_path(path);
        let options = attributes(4)?;
        unsafe {
            options.SetUINT32(&MF_SOURCE_READER_ENABLE_ADVANCED_VIDEO_PROCESSING, 1).map_err(text)?;
            if let Some(gpu) = gpu.filter(|g| g.video) {
                options.SetUnknown(&MF_SOURCE_READER_D3D_MANAGER, &gpu.manager()?.0).map_err(text)?;
                options.SetUINT32(&MF_READWRITE_ENABLE_HARDWARE_TRANSFORMS, 1).map_err(text)?;
            }
            let reader = MFCreateSourceReaderFromURL(PCWSTR(name.as_ptr()), &options).map_err(text)?;
            Self::only(reader, stream)
        }
    }

    /// The pictures of a camera.
    pub fn of_source(source: &IMFMediaSource) -> Result<Self> {
        let options = attributes(1)?;
        unsafe {
            options.SetUINT32(&MF_SOURCE_READER_ENABLE_ADVANCED_VIDEO_PROCESSING, 1).map_err(text)?;
            Self::only(MFCreateSourceReaderFromMediaSource(source, &options).map_err(text)?, VIDEO)
        }
    }

    fn only(reader: IMFSourceReader, stream: u32) -> Result<Self> {
        unsafe {
            reader.SetStreamSelection(ALL, false).map_err(text)?;
            reader.SetStreamSelection(stream, true).map_err(|_| "the file does not have this track")?;
            Ok(Self { reader: Shared(reader), stream })
        }
    }

    pub fn stored(&self) -> Result<IMFMediaType> {
        unsafe { self.reader.0.GetNativeMediaType(self.stream, 0) }.map_err(text)
    }

    pub fn now(&self) -> Result<IMFMediaType> {
        unsafe { self.reader.0.GetCurrentMediaType(self.stream) }.map_err(text)
    }

    pub fn unpack(&self, kind: &IMFMediaType) -> Result<()> {
        unsafe { self.reader.0.SetCurrentMediaType(self.stream, None, kind) }.map_err(text)
    }

    /// Frames of this size, eight bits deep, in the usual form for encoders or in RGB.
    pub fn unpack_picture(&self, form: GUID, width: u32, height: u32) -> Result<()> {
        let kind = media_type(MFMediaType_Video, form)?;
        unsafe {
            kind.SetUINT64(&MF_MT_FRAME_SIZE, pair(width, height)).map_err(text)?;
            kind.SetUINT32(&MF_MT_INTERLACE_MODE, MFVideoInterlace_Progressive.0 as u32).map_err(text)?;
            kind.SetUINT64(&MF_MT_PIXEL_ASPECT_RATIO, pair(1, 1)).map_err(text)?;
        }
        self.unpack(&kind)
    }

    pub fn seek(&self, seconds: f64) -> Result<()> {
        let place = PROPVARIANT::from((seconds * TICKS) as i64);
        unsafe { self.reader.0.SetCurrentPosition(&GUID::zeroed(), &place) }.map_err(text)
    }

    /// The next piece and its time in seconds, or `None` at the end.
    pub fn next(&self) -> Result<Option<(f64, IMFSample)>> {
        loop {
            let (mut flags, mut time, mut sample) = (0u32, 0i64, None);
            unsafe {
                self.reader.0.ReadSample(self.stream, 0, None, Some(&mut flags), Some(&mut time), Some(&mut sample)).map_err(text)?;
            }
            if let Some(sample) = sample {
                return Ok(Some((time as f64 / TICKS, sample)));
            }
            if flags & MF_SOURCE_READERF_ENDOFSTREAM.0 as u32 != 0 {
                return Ok(None);
            }
        }
    }

    pub fn seconds(&self) -> f64 {
        let length = unsafe { self.reader.0.GetPresentationAttribute(FILE, &MF_PD_DURATION) };
        length.ok().and_then(|v| u64::try_from(&v).ok()).map_or(0.0, |v| v as f64 / TICKS)
    }
}

/// How far the picture must be turned to stand upright, in degrees.
pub(crate) fn rotation(kind: &IMFMediaType) -> u32 {
    unsafe { kind.GetUINT32(&MF_MT_VIDEO_ROTATION) }.unwrap_or(0)
}

pub(crate) fn size(kind: &IMFMediaType) -> Result<(u32, u32)> {
    // Encoders store whole blocks. What is meant to be seen can be smaller.
    let mut seen = MFVideoArea::default();
    let bytes = unsafe { std::slice::from_raw_parts_mut((&raw mut seen).cast::<u8>(), size_of::<MFVideoArea>()) };
    if unsafe { kind.GetBlob(&MF_MT_MINIMUM_DISPLAY_APERTURE, bytes, None) }.is_ok() && seen.Area.cx > 0 && seen.Area.cy > 0 {
        return Ok((seen.Area.cx as u32, seen.Area.cy as u32));
    }
    let both = unsafe { kind.GetUINT64(&MF_MT_FRAME_SIZE) }.map_err(text)?;
    Ok(((both >> 32) as u32, both as u32))
}

pub(crate) fn frame_rate(kind: &IMFMediaType) -> f64 {
    let both = unsafe { kind.GetUINT64(&MF_MT_FRAME_RATE) }.unwrap_or(0);
    let (over, under) = ((both >> 32) as f64, (both as u32) as f64);
    if under > 0.0 { over / under } else { 0.0 }
}

pub fn describe(path: &Path) -> Result<Description> {
    let picture = Movie::open(path, VIDEO, None);
    let sound = Movie::open(path, SOUND, None);
    let mut about = Description { seconds: 0.0, width: 0, height: 0, frame_rate: 0.0, has_sound: sound.is_ok() };
    let one = match (&picture, &sound) {
        (Ok(one), _) | (_, Ok(one)) => one,
        (Err(e), _) => return Err(e.clone()),
    };
    about.seconds = one.seconds();
    if let Ok(picture) = &picture {
        let kind = picture.stored()?;
        let (width, height) = size(&kind)?;
        (about.width, about.height) = if rotation(&kind) % 180 == 90 { (height, width) } else { (width, height) };
        about.frame_rate = frame_rate(&kind) as f32;
        if about.seconds <= 0.0 {
            // A file that was cut off does not know its length. Its frames do.
            while let Some((time, _)) = picture.next()? {
                about.seconds = time;
            }
        }
    }
    Ok(about)
}

/// How long one of our recordings really is. One that was cut off may still promise its
/// whole length, so the end is looked at: our frames never lie further apart than half a second.
pub fn length(path: &Path) -> Result<f64> {
    let told = describe(path)?.seconds;
    let Ok(picture) = Movie::open(path, VIDEO, None) else { return Ok(told) };
    let end_from = |start: f64| {
        let mut end = 0.0f64;
        if start == 0.0 || picture.seek(start).is_ok() {
            while let Ok(Some((time, sample))) = picture.next() {
                let lasts = unsafe { sample.GetSampleDuration() }.unwrap_or(0) as f64 / TICKS;
                end = end.max(time + lasts);
            }
        }
        end
    };
    if end_from((told - 3.0).max(0.0)) > told - 1.0 {
        return Ok(told);
    }
    // Nothing there: go through all of it. The frames are read, but not unpacked.
    picture.seek(0.0)?;
    Ok(end_from(0.0))
}

/// The nearest rate that the encoder of Windows can write.
pub(crate) fn aac_bits(bits: u32) -> u32 {
    *AAC.iter().min_by_key(|b| b.abs_diff(bits)).expect("a list with four")
}

/// A file being written.
pub(crate) struct Output {
    writer: Shared<IMFSinkWriter>,
}

impl Output {
    /// `live` writes it in pieces that can be read after a crash.
    pub fn create(path: &Path, gpu: Option<&Gpu>, live: bool) -> Result<Self> {
        ready()?;
        let name = wide_path(path);
        let options = attributes(5)?;
        unsafe {
            let kind = if live { MFTranscodeContainerType_FMPEG4 } else { MFTranscodeContainerType_MPEG4 };
            options.SetGUID(&MF_TRANSCODE_CONTAINERTYPE, &kind).map_err(text)?;
            options.SetUINT32(&MF_READWRITE_ENABLE_HARDWARE_TRANSFORMS, 1).map_err(text)?;
            if live {
                // The screen does not wait for the file.
                options.SetUINT32(&MF_SINK_WRITER_DISABLE_THROTTLING, 1).map_err(text)?;
            }
            if let Some(gpu) = gpu.filter(|g| g.video) {
                options.SetUnknown(&MF_SINK_WRITER_D3D_MANAGER, &gpu.manager()?.0).map_err(text)?;
            }
            let writer = MFCreateSinkWriterFromURL(PCWSTR(name.as_ptr()), None, &options).map_err(text)?;
            Ok(Self { writer: Shared(writer) })
        }
    }

    /// A track that is written as it comes.
    pub fn copy(&self, kind: &IMFMediaType) -> Result<u32> {
        self.add(kind, kind, None)
    }

    pub fn add(&self, written: &IMFMediaType, given: &IMFMediaType, how: Option<&IMFAttributes>) -> Result<u32> {
        unsafe {
            let track = self.writer.0.AddStream(written).map_err(text)?;
            self.writer.0.SetInputMediaType(track, given, how).map_err(text)?;
            Ok(track)
        }
    }

    pub fn add_aac(&self, format: Format, bits: u32) -> Result<u32> {
        let whole = |kind: &IMFMediaType, pairs: &[(GUID, u32)]| -> Result<()> {
            pairs.iter().try_for_each(|(key, value)| unsafe { kind.SetUINT32(key, *value) }.map_err(text))
        };
        let (rate, channels) = (format.rate, format.channels as u32);
        let common = [(MF_MT_AUDIO_SAMPLES_PER_SECOND, rate), (MF_MT_AUDIO_NUM_CHANNELS, channels), (MF_MT_AUDIO_BITS_PER_SAMPLE, 16)];
        let written = media_type(MFMediaType_Audio, MFAudioFormat_AAC)?;
        whole(&written, &common)?;
        whole(&written, &[(MF_MT_AUDIO_AVG_BYTES_PER_SECOND, aac_bits(bits) / 8), (MF_MT_AAC_PAYLOAD_TYPE, 0)])?;
        let given = media_type(MFMediaType_Audio, MFAudioFormat_PCM)?;
        whole(&given, &common)?;
        whole(&given, &[(MF_MT_AUDIO_BLOCK_ALIGNMENT, channels * 2), (MF_MT_AUDIO_AVG_BYTES_PER_SECOND, rate * channels * 2)])?;
        self.add(&written, &given, None)
    }

    pub fn start(&self) -> Result<()> {
        unsafe { self.writer.0.BeginWriting() }.map_err(text)
    }

    pub fn write(&self, track: u32, sample: &IMFSample) -> Result<()> {
        unsafe { self.writer.0.WriteSample(track, sample) }.map_err(text)
    }

    /// The other tracks need not wait for this one any more.
    pub fn end(&self, track: u32) {
        let _ = unsafe { self.writer.0.NotifyEndOfSegment(track) };
    }

    pub fn finish(&self) -> Result<()> {
        unsafe { self.writer.0.Finalize() }.map_err(text)
    }

    /// Writes a whole file with sound at 44.1 or 48 kHz as AAC. `each` may stop it.
    pub fn feed_sound(&self, track: u32, wav: &Path, mut each: impl FnMut(f64) -> Result<()>) -> Result<()> {
        ready()?;
        let mut reader = Reader::open(wav).map_err(|e| e.to_string())?;
        let format = reader.format();
        let mut frame = 0u64;
        loop {
            let samples = reader.read(frame, 4096).map_err(|e| e.to_string())?;
            if samples.is_empty() {
                self.end(track);
                return Ok(());
            }
            let bytes: Vec<u8> =
                samples.iter().flat_map(|s| ((s.clamp(-1.0, 1.0) * 32767.0).round() as i16).to_le_bytes()).collect();
            let count = samples.len() as u64 / format.channels as u64;
            let place = |frame: u64| (frame as f64 / format.rate as f64 * TICKS).round() as i64;
            let sample = sample(&bytes, place(frame), place(frame + count) - place(frame))?;
            self.write(track, &sample)?;
            frame += count;
            each(frame as f64 / format.rate as f64)?;
        }
    }
}

pub(crate) fn sample(bytes: &[u8], time: i64, length: i64) -> Result<IMFSample> {
    unsafe {
        let buffer = MFCreateMemoryBuffer(bytes.len() as u32).map_err(text)?;
        let mut at = std::ptr::null_mut();
        buffer.Lock(&mut at, None, None).map_err(text)?;
        // SAFETY: the buffer was made with exactly this length.
        std::ptr::copy_nonoverlapping(bytes.as_ptr(), at, bytes.len());
        buffer.Unlock().map_err(text)?;
        buffer.SetCurrentLength(bytes.len() as u32).map_err(text)?;
        let sample = MFCreateSample().map_err(text)?;
        sample.AddBuffer(&buffer).map_err(text)?;
        sample.SetSampleTime(time).map_err(text)?;
        sample.SetSampleDuration(length).map_err(text)?;
        Ok(sample)
    }
}

/// Reads the bytes of a frame, line by line from the top. `each` gets the first `rows`
/// lines with `width` bytes.
pub(crate) fn lines(sample: &IMFSample, width: usize, rows: usize, mut each: impl FnMut(&[u8])) -> Result<()> {
    unsafe {
        let buffer = if sample.GetBufferCount().map_err(text)? == 1 {
            sample.GetBufferByIndex(0)
        } else {
            sample.ConvertToContiguousBuffer()
        }
        .map_err(text)?;
        if let Ok(flat) = buffer.cast::<IMF2DBuffer>() {
            let (mut first, mut pitch) = (std::ptr::null_mut(), 0);
            flat.Lock2D(&mut first, &mut pitch).map_err(text)?;
            for y in 0..rows {
                // SAFETY: the buffer has this many lines, each `pitch` after the last one.
                each(std::slice::from_raw_parts(first.offset(y as isize * pitch as isize), width));
            }
            return flat.Unlock2D().map_err(text);
        }
        let (mut first, mut length) = (std::ptr::null_mut(), 0);
        buffer.Lock(&mut first, None, Some(&mut length)).map_err(text)?;
        let bytes = std::slice::from_raw_parts(first, length as usize);
        bytes.chunks_exact(width).take(rows).for_each(&mut each);
        buffer.Unlock().map_err(text)
    }
}

/// Copies the picture as it is and encodes the sound beside it.
/// `progress` runs from 0 to 1 and answers `false` to stop.
pub fn join(picture: Option<&Path>, mix: Option<&Path>, out: &Path, progress: &Progress) -> Result<()> {
    let tell = |done: f64| if progress(done.clamp(0.0, 1.0)) { Ok(()) } else { Err(STOPPED.to_string()) };
    let main = picture.or(mix).ok_or("nothing to join")?;
    let seconds = describe(main)?.seconds.max(0.001);
    let alone = picture.is_none();
    let output = Output::create(out, None, false)?;
    let picture = match picture {
        Some(path) => {
            let movie = Movie::open(path, VIDEO, None)?;
            let track = output.copy(&movie.stored()?)?;
            Some((movie, track))
        }
        None => None,
    };
    let mix = match mix {
        Some(path) => {
            let format = Reader::open(path).map_err(|e| e.to_string())?.format();
            Some((path, output.add_aac(format, if format.channels == 1 { 128_000 } else { 192_000 })?))
        }
        None => None,
    };
    output.start()?;
    let output = &output;
    std::thread::scope(|threads| {
        let picture = picture.map(|(movie, track)| threads.spawn(move || copy_track(&movie, output, track, |at| tell(at / seconds))));
        let mix = mix.map(|(path, track)| {
            threads.spawn(move || output.feed_sound(track, path, |at| if alone { tell(at / seconds) } else { Ok(()) }))
        });
        for thread in [picture, mix].into_iter().flatten() {
            thread.join().map_err(|_| "writing failed")??;
        }
        Ok::<_, String>(())
    })?;
    output.finish()
}

pub(crate) fn copy_track(movie: &Movie, output: &Output, track: u32, mut each: impl FnMut(f64) -> Result<()>) -> Result<()> {
    ready()?;
    // The first time may not be zero, and then the file would start with nothing.
    let mut first = None;
    // A frame of a still screen lasts until the next one, but says that it is as short as
    // the others. The file would become shorter by that, so each waits for the next.
    let mut held: Option<(i64, IMFSample)> = None;
    while let Some((time, sample)) = movie.next()? {
        let start = *first.get_or_insert(time.min(0.0));
        if start < 0.0 {
            unsafe { sample.SetSampleTime(((time - start) * TICKS) as i64) }.map_err(text)?;
        }
        let place = placed(&sample)?;
        if let Some((before, sample)) = held.replace((place, sample)) {
            if place > before {
                unsafe { sample.SetSampleDuration(place - before) }.map_err(text)?;
            }
            output.write(track, &sample)?;
        }
        each(time)?;
    }
    if let Some((_, sample)) = held {
        output.write(track, &sample)?;
    }
    output.end(track);
    Ok(())
}

/// When a sample is unpacked. Pictures may be stored in another order than they are shown.
fn placed(sample: &IMFSample) -> Result<i64> {
    let stored = unsafe { sample.GetUINT64(&MFSampleExtension_DecodeTimestamp) };
    stored.map(|time| time as i64).or_else(|_| unsafe { sample.GetSampleTime() }).map_err(text)
}

/// The place and the length of every frame in seconds, for the tests.
#[doc(hidden)]
pub fn frames(path: &Path) -> Result<Vec<(f64, f64)>> {
    let movie = Movie::open(path, VIDEO, None)?;
    let mut all = Vec::new();
    while let Some((time, sample)) = movie.next()? {
        all.push((time, unsafe { sample.GetSampleDuration() }.unwrap_or(0) as f64 / TICKS));
    }
    Ok(all)
}

fn each_sound(path: &Path, mut each: impl FnMut(&[f32], Format) -> Result<()>) -> Result<()> {
    let movie = Movie::open(path, SOUND, None).map_err(|_| "the file has no sound")?;
    movie.unpack(&media_type(MFMediaType_Audio, MFAudioFormat_Float)?)?;
    let mut format = None;
    while let Some((_, sample)) = movie.next()? {
        // Known for certain only after the first piece was unpacked.
        let format = match format {
            Some(format) => format,
            None => {
                let kind = movie.now()?;
                let number = |key: &GUID| unsafe { kind.GetUINT32(key) }.map_err(text);
                let rate = number(&MF_MT_AUDIO_SAMPLES_PER_SECOND)?;
                *format.insert(Format { rate, channels: number(&MF_MT_AUDIO_NUM_CHANNELS)? as u16 })
            }
        };
        unsafe {
            let buffer = sample.ConvertToContiguousBuffer().map_err(text)?;
            let (mut first, mut length) = (std::ptr::null_mut(), 0);
            buffer.Lock(&mut first, None, Some(&mut length)).map_err(text)?;
            let bytes = std::slice::from_raw_parts(first, length as usize);
            let samples: Vec<f32> = bytes.chunks_exact(4).map(|b| f32::from_le_bytes([b[0], b[1], b[2], b[3]])).collect();
            buffer.Unlock().map_err(text)?;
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
            writer = Some(Writer::create(out, format).map_err(|e| e.to_string())?);
        }
        writer.as_mut().expect("just made").write(samples).map_err(|e| e.to_string())
    })?;
    writer.ok_or("the file has no sound")?.finish().map(drop).map_err(|e| e.to_string())
}

/// A sound that is unpacked beside a copy and is gone with it.
pub(crate) struct Unpacked(PathBuf);

impl Unpacked {
    /// The sound in a form that the encoder takes: 44.1 or 48 kHz, one or two channels.
    pub fn new(path: &Path, folder: &Path) -> Result<Self> {
        static COUNT: AtomicU64 = AtomicU64::new(0);
        let name = |part| format!("boncuk-sound-{}-{}-{part}.wav", std::process::id(), COUNT.fetch_add(1, Ordering::Relaxed));
        let raw = Self(folder.join(name("raw")));
        extract_sound(path, &raw.0)?;
        let reader = Reader::open(&raw.0).map_err(|e| e.to_string())?;
        let format = reader.format();
        if matches!(format.rate, 44_100 | 48_000) && format.channels <= 2 {
            return Ok(raw);
        }
        let length = (reader.frames() as f64 / format.rate as f64 * 1e6) as u64;
        let whole = Clip { file: raw.0.clone(), start: 0, length, at: 0 };
        let made = Self(folder.join(name("even")));
        let plain = Polish { noise: Noise::Off, loudness: Loudness::Untouched, soften_plosives: false };
        audio::render(&[], &[whole], length, plain, &made.0, &|_| true).map_err(|e| e.to_string())?;
        Ok(made)
    }

    pub fn path(&self) -> &Path {
        &self.0
    }

    pub fn format(&self) -> Result<Format> {
        Ok(Reader::open(&self.0).map_err(|e| e.to_string())?.format())
    }
}

impl Drop for Unpacked {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.0);
    }
}

/// `count` bars from 0 to 1 for the player.
pub fn waveform(path: &Path, count: usize) -> Result<Vec<f32>> {
    let mut bars = Vec::new();
    let mut meter = None;
    each_sound(path, |samples, format| {
        meter.get_or_insert_with(|| audio::Bars::new(format)).add(samples, |bar| bars.push(bar));
        Ok(())
    })?;
    if bars.is_empty() {
        return Ok(vec![0.0; count]);
    }
    let loudest = bars.iter().fold(0.05f32, |a, b| a.max(*b));
    let part = |i: usize| i * bars.len() / count;
    Ok((0..count)
        .map(|i| bars[part(i)..part(i + 1).max(part(i) + 1).min(bars.len())].iter().fold(0.0f32, |a, b| a.max(*b)) / loudest)
        .collect())
}
