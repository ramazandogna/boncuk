//! ScreenCaptureKit and cpal into one fragmented QuickTime file with three tracks:
//! picture, the Mac's sound, the microphone.

use std::ffi::c_void;
use std::ptr::{NonNull, null, null_mut};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, mpsc};
use std::time::{Duration, Instant};

use block2::RcBlock;
use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use dispatch2::DispatchQueue;
use objc2::rc::Retained;
use objc2::runtime::{AnyObject, ProtocolObject};
use objc2::{AnyThread, DefinedClass, define_class, msg_send};
use objc2_av_foundation::*;
use objc2_avf_audio::{AVFormatIDKey, AVNumberOfChannelsKey, AVSampleRateKey};
use objc2_core_audio_types::{
    AudioStreamBasicDescription, kAudioFormatFlagIsFloat, kAudioFormatFlagIsPacked,
    kAudioFormatLinearPCM, kAudioFormatMPEG4AAC,
};
use objc2_core_foundation::{CFDictionary, CFNumber, CFRetained, CFString};
use objc2_core_graphics::{CGMainDisplayID, kCGColorSpaceSRGB};
use objc2_core_media::*;
use objc2_core_video::CVImageBuffer;
use objc2_foundation::{
    NSArray, NSDictionary, NSError, NSNumber, NSObject, NSObjectProtocol, NSString, NSURL,
};
use objc2_screen_capture_kit::*;

use crate::windows::{self, FirstWindows, WindowId};
use crate::{Options, Result};

/// A still screen sends no new frames. The last one is written again this often,
/// otherwise the file would stop growing and a crash could lose minutes.
const REPEAT_AFTER: f64 = 0.5;
const FRAGMENT_SECONDS: f64 = 1.0;
const FRAMES_PER_SECOND: i32 = 60;
const LATE_WINDOWS_AFTER: Duration = Duration::from_secs(4);

/// For Apple objects that are documented as usable from any thread.
struct Shared<T>(T);
unsafe impl<T> Send for Shared<T> {}
unsafe impl<T> Sync for Shared<T> {}

#[derive(Default)]
struct Clock {
    start: Option<f64>,
    last_video: f64,
    last_image: Option<Shared<CFRetained<CVImageBuffer>>>,
}

struct Sink {
    writer: Shared<Retained<AVAssetWriter>>,
    video: Shared<Retained<AVAssetWriterInput>>,
    mac_sound: Shared<Retained<AVAssetWriterInput>>,
    microphone: Shared<Retained<AVAssetWriterInput>>,
    clock: Mutex<Clock>,
    video_count: AtomicU64,
    repeat_count: AtomicU64,
    mac_count: AtomicU64,
    mic_count: AtomicU64,
    dropped: AtomicU64,
}

impl Sink {
    fn append(&self, input: &AVAssetWriterInput, sample: &CMSampleBuffer, count: &AtomicU64) {
        let written = unsafe { input.isReadyForMoreMediaData() && input.appendSampleBuffer(sample) };
        let counter = if written { count } else { &self.dropped };
        counter.fetch_add(1, Ordering::Relaxed);
    }

    fn started_before(&self, time: f64) -> bool {
        self.clock.lock().unwrap().start.is_some_and(|start| time >= start)
    }

    fn screen(&self, sample: &CMSampleBuffer) {
        let time = unsafe { sample.presentation_time_stamp() };
        let seconds = unsafe { time.seconds() };
        let mut clock = self.clock.lock().unwrap();
        if frame_status(sample) == Some(SCFrameStatus::Complete.0) {
            let Some(image) = (unsafe { sample.image_buffer() }) else { return };
            if clock.start.is_none() {
                unsafe { self.writer.0.startSessionAtSourceTime(time) };
                clock.start = Some(seconds);
            }
            clock.last_video = seconds;
            clock.last_image = Some(Shared(image));
            self.append(&self.video.0, sample, &self.video_count);
        } else if seconds - clock.last_video >= REPEAT_AFTER {
            self.repeat_last(&mut clock, time);
        }
    }

    fn repeat_last(&self, clock: &mut Clock, time: CMTime) {
        let Some(image) = &clock.last_image else { return };
        unsafe {
            let mut format: *const CMVideoFormatDescription = null();
            let status = CMVideoFormatDescriptionCreateForImageBuffer(None, &image.0, NonNull::from(&mut format));
            assert_eq!(status, 0, "video format");
            let format = CFRetained::from_raw(NonNull::new(format.cast_mut()).unwrap());
            let mut timing = CMSampleTimingInfo {
                duration: kCMTimeInvalid,
                presentationTimeStamp: time,
                decodeTimeStamp: kCMTimeInvalid,
            };
            let mut sample = null_mut();
            let status = CMSampleBuffer::create_ready_with_image_buffer(
                None, &image.0, &format, NonNull::from(&mut timing), NonNull::from(&mut sample),
            );
            assert_eq!(status, 0, "repeated frame");
            let sample = CFRetained::from_raw(NonNull::new(sample).unwrap());
            clock.last_video = time.seconds();
            self.append(&self.video.0, &sample, &self.repeat_count);
        }
    }

    fn mac_sound(&self, sample: &CMSampleBuffer) {
        if self.started_before(unsafe { sample.presentation_time_stamp().seconds() }) {
            self.append(&self.mac_sound.0, sample, &self.mac_count);
        }
    }

    fn microphone(&self, data: &[f32], format: &CMFormatDescription, channels: usize, rate: i32, nanos: i64) {
        if !self.started_before(nanos as f64 / 1e9) {
            return;
        }
        let sample = pcm_sample(data, format, channels, rate, nanos);
        self.append(&self.microphone.0, &sample, &self.mic_count);
    }

    fn report(&self, label: &str) {
        let n = |c: &AtomicU64| c.load(Ordering::Relaxed);
        eprintln!(
            "{label}: frames {} repeated {} mac {} mic {} dropped {} writer {:?}",
            n(&self.video_count), n(&self.repeat_count), n(&self.mac_count),
            n(&self.mic_count), n(&self.dropped), unsafe { self.writer.0.status() },
        );
    }
}

define_class!(
    // SAFETY: NSObject has no subclassing requirements and there is no Drop.
    #[unsafe(super(NSObject))]
    #[ivars = Arc<Sink>]
    struct Output;

    unsafe impl NSObjectProtocol for Output {}

    unsafe impl SCStreamOutput for Output {
        #[unsafe(method(stream:didOutputSampleBuffer:ofType:))]
        unsafe fn did_output(&self, _stream: &SCStream, sample: &CMSampleBuffer, kind: SCStreamOutputType) {
            match kind {
                SCStreamOutputType::Screen => self.ivars().screen(sample),
                SCStreamOutputType::Audio => self.ivars().mac_sound(sample),
                _ => {}
            }
        }
    }

    unsafe impl SCStreamDelegate for Output {
        #[unsafe(method(stream:didStopWithError:))]
        unsafe fn did_stop(&self, _stream: &SCStream, error: &NSError) {
            eprintln!("stream stopped: {error}");
        }
    }
);

pub fn record(options: &Options, first: FirstWindows) -> Result<()> {
    // The window server needs a moment to list windows that were just opened.
    std::thread::sleep(Duration::from_millis(500));

    let content = shareable_content()?;
    let display_id = CGMainDisplayID();
    let display = unsafe { content.0.displays() }
        .iter()
        .find(|d| unsafe { d.displayID() } == display_id)
        .ok_or("main display not found")?;
    let filter = make_filter(&content.0, &display, &[first.camera], options.unfiltered)?;

    let scale = unsafe { filter.pointPixelScale() } as f64;
    let size = unsafe { filter.contentRect() }.size;
    let (width, height) = ((size.width * scale) as usize & !1, (size.height * scale) as usize & !1);
    eprintln!("display {display_id}: {width}x{height}");

    let mic = cpal::default_host().default_input_device().ok_or("no microphone")?;
    let mic_config = mic.default_input_config().map_err(|e| e.to_string())?;
    if mic_config.sample_format() != cpal::SampleFormat::F32 {
        return Err(format!("unexpected microphone format {}", mic_config.sample_format()));
    }
    let (channels, rate) = (mic_config.channels() as usize, mic_config.sample_rate());
    eprintln!("microphone: {} channel(s), {rate} Hz", channels);

    let sink = Arc::new(open_writer(options, width, height, channels, rate)?);

    let stream = unsafe {
        let config = SCStreamConfiguration::new();
        config.setWidth(width);
        config.setHeight(height);
        config.setMinimumFrameInterval(CMTime::new(1, FRAMES_PER_SECOND));
        config.setQueueDepth(8);
        // The default is the display's own space (P3), which the file would label as BT.709.
        config.setColorSpaceName(kCGColorSpaceSRGB);
        config.setCapturesAudio(true);
        config.setSampleRate(48_000);
        config.setChannelCount(2);
        config.setExcludesCurrentProcessAudio(true);
        let output: Retained<Output> = {
            let this = Output::alloc().set_ivars(sink.clone());
            msg_send![super(this), init]
        };
        let stream = SCStream::initWithFilter_configuration_delegate(
            SCStream::alloc(), &filter, &config, Some(ProtocolObject::from_ref(&*output)),
        );
        for (kind, name) in [(SCStreamOutputType::Screen, "screen"), (SCStreamOutputType::Audio, "sound")] {
            stream
                .addStreamOutput_type_sampleHandlerQueue_error(
                    ProtocolObject::from_ref(&*output), kind, Some(&DispatchQueue::new(name, None)),
                )
                .map_err(|e| e.to_string())?;
        }
        // The stream does not keep its output alive.
        std::mem::forget(output);
        stream
    };
    wait(|done| unsafe { stream.startCaptureWithCompletionHandler(Some(done)) })?;

    let mic_sink = sink.clone();
    let format = Shared(pcm_format(channels, rate));
    let mic_stream = mic
        .build_input_stream(
            mic_config.into(),
            move |data: &[f32], info: &cpal::InputCallbackInfo| {
                let format = &format;
                // cpal reports the capture time on the same host clock as ScreenCaptureKit.
                let nanos = info.timestamp().capture.as_nanos() as i64;
                mic_sink.microphone(data, &format.0, channels, rate as i32, nanos);
            },
            |e| eprintln!("microphone: {e}"),
            None,
        )
        .map_err(|e| e.to_string())?;
    mic_stream.play().map_err(|e| e.to_string())?;

    let started = Instant::now();
    let end = Duration::from_secs(options.seconds);
    let mut late_opened = false;
    while started.elapsed() < end {
        std::thread::sleep(Duration::from_millis(500));
        sink.report(&format!("{:.1}s", started.elapsed().as_secs_f64()));
        if !late_opened && started.elapsed() >= LATE_WINDOWS_AFTER {
            late_opened = true;
            let late = windows::open_late();
            // A second with the old filter shows what happens before the update.
            std::thread::sleep(Duration::from_secs(1));
            let content = shareable_content()?;
            let filter = make_filter(&content.0, &display, &[first.camera, late.picture], options.unfiltered)?;
            wait(|done| unsafe { stream.updateContentFilter_completionHandler(&filter, Some(done)) })?;
            eprintln!("{:.1}s: picture window added to the filter", started.elapsed().as_secs_f64());
        }
    }

    drop(mic_stream);
    wait(|done| unsafe { stream.stopCaptureWithCompletionHandler(Some(done)) })?;
    let now = unsafe { CMClock::host_time_clock().time() };
    sink.repeat_last(&mut sink.clock.lock().unwrap(), now);
    unsafe {
        for input in [&sink.video, &sink.mac_sound, &sink.microphone] {
            input.0.markAsFinished();
        }
        let (tx, rx) = mpsc::channel();
        sink.writer.0.finishWritingWithCompletionHandler(&RcBlock::new(move || {
            let _ = tx.send(());
        }));
        rx.recv_timeout(Duration::from_secs(30)).map_err(|_| "finishing timed out")?;
    }
    sink.report("finished");
    match unsafe { sink.writer.0.error() } {
        Some(e) => Err(e.to_string()),
        None => Ok(()),
    }
}

/// Everything on the display except this app, plus the listed windows of this app.
fn make_filter(
    content: &SCShareableContent, display: &SCDisplay, keep: &[WindowId], unfiltered: bool,
) -> Result<Retained<SCContentFilter>> {
    let pid = std::process::id() as i32;
    let kept: Vec<_> = unsafe { content.windows() }
        .iter()
        .filter(|w| keep.contains(&unsafe { w.windowID() }))
        .collect();
    if kept.len() != keep.len() {
        return Err(format!("found {} of {} windows to keep", kept.len(), keep.len()));
    }
    let apps: Vec<_> = unsafe { content.applications() }
        .iter()
        .filter(|a| !unfiltered && unsafe { a.processID() } == pid)
        .collect();
    if !unfiltered && apps.len() != 1 {
        return Err(format!("found this app {} times", apps.len()));
    }
    let exceptions = if unfiltered { Vec::new() } else { kept };
    Ok(unsafe {
        SCContentFilter::initWithDisplay_excludingApplications_exceptingWindows(
            SCContentFilter::alloc(), display,
            &NSArray::from_retained_slice(&apps), &NSArray::from_retained_slice(&exceptions),
        )
    })
}

fn shareable_content() -> Result<Shared<Retained<SCShareableContent>>> {
    let (tx, rx) = mpsc::channel();
    let done = RcBlock::new(move |content: *mut SCShareableContent, error: *mut NSError| {
        let result = match unsafe { Retained::retain(content) } {
            Some(content) => Ok(Shared(content)),
            None => Err(unsafe { error.as_ref() }.map_or("no content".into(), |e| e.to_string())),
        };
        let _ = tx.send(result);
    });
    unsafe { SCShareableContent::getShareableContentWithCompletionHandler(&done) };
    rx.recv_timeout(Duration::from_secs(10)).map_err(|_| "no answer from ScreenCaptureKit")?
}

fn wait(start: impl FnOnce(&block2::DynBlock<dyn Fn(*mut NSError)>)) -> Result<()> {
    let (tx, rx) = mpsc::channel();
    let done = RcBlock::new(move |error: *mut NSError| {
        let _ = tx.send(unsafe { error.as_ref() }.map(|e| e.to_string()));
    });
    start(&done);
    match rx.recv_timeout(Duration::from_secs(10)) {
        Ok(None) => Ok(()),
        Ok(Some(e)) => Err(e),
        Err(_) => Err("no answer from ScreenCaptureKit".into()),
    }
}

fn frame_status(sample: &CMSampleBuffer) -> Option<isize> {
    unsafe {
        let attachments = sample.sample_attachments_array(false)?;
        if attachments.count() == 0 {
            return None;
        }
        let first = attachments.value_at_index(0).cast::<CFDictionary>().as_ref()?;
        // SCStreamFrameInfo keys are NSStrings, which are toll-free bridged.
        let key: *const CFString = (SCStreamFrameInfoStatus as *const NSString).cast();
        let value = first.value(key.cast()).cast::<CFNumber>().as_ref()?;
        value.as_isize()
    }
}

fn open_writer(options: &Options, width: usize, height: usize, channels: usize, rate: u32) -> Result<Sink> {
    let path = options.file.to_str().ok_or("path is not UTF-8")?;
    let url = NSURL::fileURLWithPath(&NSString::from_str(path));
    unsafe {
        let writer = AVAssetWriter::assetWriterWithURL_fileType_error(&url, AVFileTypeQuickTimeMovie.unwrap())
            .map_err(|e| e.to_string())?;
        writer.setMovieFragmentInterval(CMTime::with_seconds(FRAGMENT_SECONDS, 600));

        let codec: &AnyObject = AVVideoCodecTypeHEVC.unwrap();
        let video = settings(&[
            (AVVideoCodecKey.unwrap(), codec),
            (AVVideoWidthKey.unwrap(), &NSNumber::new_usize(width)),
            (AVVideoHeightKey.unwrap(), &NSNumber::new_usize(height)),
        ]);
        let sound = |channels: usize, rate: u32| {
            settings(&[
                (AVFormatIDKey.unwrap(), &NSNumber::new_u32(kAudioFormatMPEG4AAC)),
                (AVSampleRateKey.unwrap(), &NSNumber::new_u32(rate)),
                (AVNumberOfChannelsKey.unwrap(), &NSNumber::new_usize(channels)),
            ])
        };
        let add = |kind: &AVMediaType, settings: &NSDictionary<NSString, AnyObject>| {
            let input = AVAssetWriterInput::assetWriterInputWithMediaType_outputSettings(kind, Some(settings));
            input.setExpectsMediaDataInRealTime(true);
            if !writer.canAddInput(&input) {
                return Err("the writer refused a track".to_string());
            }
            writer.addInput(&input);
            Ok(Shared(input))
        };
        let video = add(AVMediaTypeVideo.unwrap(), &video)?;
        let mac_sound = add(AVMediaTypeAudio.unwrap(), &sound(2, 48_000))?;
        let microphone = add(AVMediaTypeAudio.unwrap(), &sound(channels, rate))?;
        if !writer.startWriting() {
            return Err(writer.error().map_or("cannot write".into(), |e| e.to_string()));
        }
        Ok(Sink {
            writer: Shared(writer),
            video,
            mac_sound,
            microphone,
            clock: Mutex::default(),
            video_count: AtomicU64::new(0),
            repeat_count: AtomicU64::new(0),
            mac_count: AtomicU64::new(0),
            mic_count: AtomicU64::new(0),
            dropped: AtomicU64::new(0),
        })
    }
}

fn settings(pairs: &[(&NSString, &AnyObject)]) -> Retained<NSDictionary<NSString, AnyObject>> {
    let (keys, values): (Vec<_>, Vec<_>) = pairs.iter().copied().unzip();
    NSDictionary::from_slices(&keys, &values)
}

fn pcm_format(channels: usize, rate: u32) -> CFRetained<CMFormatDescription> {
    let frame = (channels * size_of::<f32>()) as u32;
    let mut description = AudioStreamBasicDescription {
        mSampleRate: rate as f64,
        mFormatID: kAudioFormatLinearPCM,
        mFormatFlags: kAudioFormatFlagIsFloat | kAudioFormatFlagIsPacked,
        mBytesPerPacket: frame,
        mFramesPerPacket: 1,
        mBytesPerFrame: frame,
        mChannelsPerFrame: channels as u32,
        mBitsPerChannel: 32,
        mReserved: 0,
    };
    let mut format = null();
    unsafe {
        let status = CMAudioFormatDescriptionCreate(
            None, NonNull::from(&mut description), 0, null(), 0, null(), None, NonNull::from(&mut format),
        );
        assert_eq!(status, 0, "microphone format");
        CFRetained::from_raw(NonNull::new(format.cast_mut()).unwrap())
    }
}

fn pcm_sample(
    data: &[f32], format: &CMFormatDescription, channels: usize, rate: i32, nanos: i64,
) -> CFRetained<CMSampleBuffer> {
    let bytes = size_of_val(data);
    unsafe {
        let mut block = null_mut();
        let status = CMBlockBuffer::create_with_memory_block(
            None, null_mut(), bytes, None, null(), 0, bytes,
            kCMBlockBufferAssureMemoryNowFlag, NonNull::from(&mut block),
        );
        assert_eq!(status, 0, "microphone block");
        let block = CFRetained::from_raw(NonNull::new(block).unwrap());
        let source = NonNull::new(data.as_ptr().cast_mut().cast::<c_void>()).unwrap();
        assert_eq!(CMBlockBuffer::replace_data_bytes(source, &block, 0, bytes), 0, "microphone copy");

        let timing = CMSampleTimingInfo {
            duration: CMTime::new(1, rate),
            presentationTimeStamp: CMTime::new(nanos, 1_000_000_000),
            decodeTimeStamp: kCMTimeInvalid,
        };
        let size = channels * size_of::<f32>();
        let mut sample = null_mut();
        let status = CMSampleBuffer::create_ready(
            None, Some(&block), Some(format), (data.len() / channels) as isize,
            1, &timing, 1, &size, NonNull::from(&mut sample),
        );
        assert_eq!(status, 0, "microphone sample");
        CFRetained::from_raw(NonNull::new(sample).unwrap())
    }
}
