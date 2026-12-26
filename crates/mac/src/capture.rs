//! Records the screen into a session folder.
//!
//! Our own windows are left out by the filter; the camera and picture windows are
//! named as exceptions. The picture is written in fragments of one second.

use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, mpsc};
use std::time::Duration;

use block2::RcBlock;
use boncuk_core::settings::{Quality, Resolution};
use boncuk_core::timeline::Timeline;
use dispatch2::DispatchQueue;
use objc2::rc::Retained;
use objc2::runtime::{AnyObject, ProtocolObject};
use objc2::{AnyThread, DefinedClass, define_class, msg_send};
use objc2_av_foundation::*;
use objc2_core_foundation::{CFDictionary, CFNumber, CFRetained, CFString, CGPoint, CGRect, CGSize};
use objc2_core_graphics::kCGColorSpaceSRGB;
use objc2_core_media::{CMClock, CMSampleBuffer, CMTime};
use objc2_core_video::CVImageBuffer;
use objc2_foundation::{NSArray, NSError, NSNumber, NSObject, NSObjectProtocol, NSString};
use objc2_screen_capture_kit::*;

use crate::Result;
use crate::ffi::{Shared, image_sample, pcm_of, settings, text, wait};
use crate::media::{Output as File, video};
use crate::microphone::Microphone;
use boncuk_core::session::{PICTURE, SoundInput, Sounds, Track};

/// A still screen sends no frames. The last one is written again this often, or
/// the file would stop growing and a crash could lose minutes.
const REPEAT_AFTER: f64 = 0.5;
/// This Mac encodes full size at about 91 frames a second, and 2560 at 150.
const WIDEST_AT_120: f64 = 2560.0;
const TIMESCALE: i32 = 60_000;

pub type WindowId = u32;

/// What to record. Rectangles are in points from the top left of the main display.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Target {
    Display(u32),
    Window { id: WindowId, frame: CGRect },
    Region(CGRect),
}

#[derive(Clone, Debug)]
pub struct Options {
    pub target: Target,
    pub frame_rate: u32,
    pub quality: Quality,
    pub resolution: Resolution,
    pub show_cursor: bool,
    pub microphone: Option<String>,
    pub use_microphone: bool,
    pub use_mac_sound: bool,
}

pub struct Recording {
    stream: Shared<Retained<SCStream>>,
    config: Shared<Retained<SCStreamConfiguration>>,
    sink: Arc<Sink>,
    sounds: Sounds,
    input: SoundInput,
    microphone: Option<Microphone>,
    options: Options,
    on_error: Arc<dyn Fn(String) + Send + Sync>,
}

/// Shared with the capture queues.
struct Sink {
    file: File,
    picture: Shared<Retained<AVAssetWriterInput>>,
    state: Mutex<State>,
    mac_sound: AtomicBool,
    sounds: Mutex<Option<SoundInput>>,
    on_error: Arc<dyn Fn(String) + Send + Sync>,
}

#[derive(Default)]
struct State {
    timeline: Timeline,
    image: Option<Shared<CFRetained<CVImageBuffer>>>,
    /// Place of the last written frame.
    last: f64,
    finished: bool,
}

pub(crate) fn now() -> f64 {
    unsafe { CMClock::host_time_clock().time().seconds() }
}

impl Sink {
    fn picture(&self, sample: &CMSampleBuffer) {
        let time = unsafe { sample.presentation_time_stamp().seconds() };
        let mut state = self.state.lock().unwrap();
        if state.finished {
            return;
        }
        let fresh = frame_status(sample) == Some(SCFrameStatus::Complete.0);
        if fresh {
            let Some(image) = (unsafe { sample.image_buffer() }) else { return };
            state.timeline.start(time);
            state.image = Some(Shared(image));
        }
        let Some(place) = state.timeline.place(time) else { return };
        if fresh || place - state.last >= REPEAT_AFTER {
            self.write_frame(&mut state, place);
        }
    }

    /// Writes the current image at `place`. Times must grow, so an older one is skipped.
    fn write_frame(&self, state: &mut State, place: f64) {
        let Some(image) = &state.image else { return };
        if place <= state.last && state.last > 0.0 {
            return;
        }
        let sample = image_sample(&image.0, unsafe { CMTime::with_seconds(place, TIMESCALE) });
        let written = sample.map(|sample| unsafe {
            // A full encoder drops this frame. The next one shows the newer picture.
            !self.picture.0.isReadyForMoreMediaData() || self.picture.0.appendSampleBuffer(&sample)
        });
        if written == Ok(true) {
            state.last = place;
        } else {
            state.finished = true;
            (self.on_error)(written.err().unwrap_or_else(|| self.file.error()));
        }
    }

    fn sound(&self, track: Track, samples: impl FnOnce() -> Option<(Vec<f32>, boncuk_core::wav::Format)>, time: f64) {
        let Some(place) = self.state.lock().unwrap().timeline.place(time) else { return };
        let Some((samples, format)) = samples() else { return };
        if let Some(input) = &*self.sounds.lock().unwrap() {
            input.add(track, format, place, samples);
        }
    }
}

define_class!(
    // SAFETY: NSObject has no subclassing requirements and there is no Drop.
    #[unsafe(super(NSObject))]
    #[ivars = Arc<Sink>]
    struct Listener;

    unsafe impl NSObjectProtocol for Listener {}

    unsafe impl SCStreamOutput for Listener {
        #[unsafe(method(stream:didOutputSampleBuffer:ofType:))]
        unsafe fn did_output(&self, _stream: &SCStream, sample: &CMSampleBuffer, kind: SCStreamOutputType) {
            let sink = self.ivars();
            match kind {
                SCStreamOutputType::Screen => sink.picture(sample),
                SCStreamOutputType::Audio if sink.mac_sound.load(Ordering::Relaxed) => {
                    sink.sound(Track::Mac, || pcm_of(sample), unsafe { sample.presentation_time_stamp().seconds() });
                }
                _ => {}
            }
        }
    }

    unsafe impl SCStreamDelegate for Listener {
        #[unsafe(method(stream:didStopWithError:))]
        unsafe fn did_stop(&self, _stream: &SCStream, error: &NSError) {
            (self.ivars().on_error)(text(error));
        }
    }
);

impl Recording {
    /// `keep` are our windows that belong in the picture. `on_error` is called when
    /// the recording cannot go on; what was recorded can still be finished.
    pub fn start(
        folder: &Path,
        options: Options,
        keep: &[WindowId],
        on_error: impl Fn(String) + Send + Sync + 'static,
    ) -> Result<Self> {
        let on_error: Arc<dyn Fn(String) + Send + Sync> = Arc::new(on_error);
        let (filter, source) = make_filter(options.target, keep)?;
        let scale = unsafe { filter.pointPixelScale() } as f64;
        let config = configure(&options, source, scale);
        let size = unsafe { (config.width(), config.height()) };

        std::fs::create_dir_all(folder).map_err(|e| e.to_string())?;
        let (file, picture) = open_picture(&folder.join(PICTURE), size, &options)?;
        let error = on_error.clone();
        let sounds = Sounds::create(folder, move |e| error(e))?;
        let sink = Arc::new(Sink {
            file,
            picture,
            state: Mutex::default(),
            mac_sound: AtomicBool::new(options.use_mac_sound),
            sounds: Mutex::new(Some(sounds.input())),
            on_error: on_error.clone(),
        });

        let listener: Retained<Listener> = {
            let this = Listener::alloc().set_ivars(sink.clone());
            unsafe { msg_send![super(this), init] }
        };
        let stream = unsafe {
            let delegate = ProtocolObject::from_ref(&*listener);
            SCStream::initWithFilter_configuration_delegate(SCStream::alloc(), &filter, &config, Some(delegate))
        };
        for (kind, queue) in [(SCStreamOutputType::Screen, "boncuk.picture"), (SCStreamOutputType::Audio, "boncuk.sound")] {
            unsafe {
                stream.addStreamOutput_type_sampleHandlerQueue_error(
                    ProtocolObject::from_ref(&*listener),
                    kind,
                    Some(&DispatchQueue::new(queue, None)),
                )
            }
            .map_err(|e| text(&e))?;
        }
        // The stream does not keep its listener alive, and may call it a last time
        // after stopping. One small object per recording is left behind on purpose.
        std::mem::forget(listener);
        wait(|done| unsafe { stream.startCaptureWithCompletionHandler(Some(done)) })?;

        let input = sounds.input();
        let mut recording = Self {
            stream: Shared(stream),
            config: Shared(config),
            sink,
            sounds,
            input,
            microphone: None,
            on_error,
            options: Options { use_microphone: false, ..options.clone() },
        };
        if options.use_microphone {
            recording.set_microphone(true)?;
        }
        Ok(recording)
    }

    /// Seconds recorded so far, without the pauses.
    pub fn length(&self) -> f64 {
        self.sink.state.lock().unwrap().timeline.length(now())
    }

    pub fn pause(&self) {
        let mut state = self.sink.state.lock().unwrap();
        let now = now();
        // The last picture stays until the pause, also when nothing moved.
        if let Some(place) = state.timeline.place(now) {
            self.sink.write_frame(&mut state, place);
        }
        state.timeline.pause(now);
    }

    pub fn resume(&self) {
        self.sink.state.lock().unwrap().timeline.resume(now());
    }

    pub fn set_microphone(&mut self, on: bool) -> Result<()> {
        self.options.use_microphone = on;
        if !on {
            self.microphone = None;
            self.input.end(Track::Microphone);
            return Ok(());
        }
        let sink = self.sink.clone();
        let on_error = self.on_error.clone();
        self.microphone = Some(Microphone::open(
            self.options.microphone.as_deref(),
            move |samples, format, time| sink.sound(Track::Microphone, || Some((samples.to_vec(), format)), time),
            move |e| on_error(e),
        )?);
        Ok(())
    }

    pub fn set_mac_sound(&self, on: bool) {
        self.sink.mac_sound.store(on, Ordering::Relaxed);
        if !on {
            self.input.end(Track::Mac);
        }
    }

    /// Changes which of our windows are in the picture.
    pub fn set_windows(&self, keep: &[WindowId]) -> Result<()> {
        let (filter, _) = make_filter(self.options.target, keep)?;
        wait(|done| unsafe { self.stream.0.updateContentFilter_completionHandler(&filter, Some(done)) })
    }

    /// Keeps a recorded window in view after it was moved.
    pub fn follow(&mut self, frame: CGRect) -> Result<()> {
        let Target::Window { id, frame: old } = self.options.target else { return Ok(()) };
        if old == frame {
            return Ok(());
        }
        self.options.target = Target::Window { id, frame };
        let content = shareable_content()?;
        let display = display_under(&content.0, frame)?;
        unsafe { self.config.0.setSourceRect(relative(frame, display.frame())) };
        wait(|done| unsafe { self.stream.0.updateConfiguration_completionHandler(&self.config.0, Some(done)) })
    }

    pub fn target(&self) -> Target {
        self.options.target
    }

    /// Closes every file. The folder can be finished after this.
    pub fn stop(mut self) -> Result<()> {
        let end = now();
        self.microphone = None;
        // It may have stopped by itself, for example when a display was unplugged.
        let _ = wait(|done| unsafe { self.stream.0.stopCaptureWithCompletionHandler(Some(done)) });
        {
            let mut state = self.sink.state.lock().unwrap();
            if !state.timeline.is_started() {
                return Err("nothing was recorded".into());
            }
            if let (false, Some(place)) = (state.finished, state.timeline.place(end)) {
                self.sink.write_frame(&mut state, place);
            }
            state.finished = true;
        }
        self.sink.sounds.lock().unwrap().take();
        drop(self.input);
        unsafe { self.sink.picture.0.markAsFinished() };
        // Sound first: it is written even if the picture cannot be closed.
        let sounds = self.sounds.finish();
        self.sink.file.finish().and(sounds)
    }
}

fn open_picture(
    path: &Path,
    (width, height): (usize, usize),
    options: &Options,
) -> Result<(File, Shared<Retained<AVAssetWriterInput>>)> {
    let quality = match options.quality {
        Quality::Best => 0.8,
        Quality::High => 0.65,
        Quality::Balanced => 0.5,
    };
    unsafe {
        let file = File::create(path, AVFileTypeQuickTimeMovie.unwrap())?;
        file.writer.0.setMovieFragmentInterval(CMTime::new(1, 1));
        let codec: &AnyObject = AVVideoCodecTypeHEVC.unwrap();
        let compression = settings(&[
            (AVVideoQualityKey.unwrap(), &NSNumber::new_f64(quality)),
            (AVVideoExpectedSourceFrameRateKey.unwrap(), &NSNumber::new_u32(options.frame_rate)),
            (AVVideoMaxKeyFrameIntervalDurationKey.unwrap(), &NSNumber::new_f64(2.0)),
        ]);
        let input = AVAssetWriterInput::assetWriterInputWithMediaType_outputSettings(
            video(),
            Some(&settings(&[
                (AVVideoCodecKey.unwrap(), codec),
                (AVVideoWidthKey.unwrap(), &NSNumber::new_usize(width)),
                (AVVideoHeightKey.unwrap(), &NSNumber::new_usize(height)),
                (AVVideoCompressionPropertiesKey.unwrap(), &compression),
            ])),
        );
        input.setExpectsMediaDataInRealTime(true);
        input.setMediaTimeScale(TIMESCALE);
        let input = file.add(input)?;
        file.start()?;
        Ok((file, input))
    }
}

fn configure(options: &Options, source: CGRect, scale: f64) -> Retained<SCStreamConfiguration> {
    let (mut width, mut height) = options.resolution.fit(source.size.width * scale, source.size.height * scale);
    if options.frame_rate == 120 && width > WIDEST_AT_120 {
        height *= WIDEST_AT_120 / width;
        width = WIDEST_AT_120;
    }
    // Encoders want even sizes.
    let even = |v: f64| ((v / 2.0).round() as usize * 2).max(2);
    unsafe {
        let config = SCStreamConfiguration::new();
        config.setWidth(even(width));
        config.setHeight(even(height));
        config.setSourceRect(source);
        config.setMinimumFrameInterval(CMTime::new(1, options.frame_rate as i32));
        config.setQueueDepth(8);
        config.setShowsCursor(options.show_cursor);
        // The default is the display's own space, which the file would label as BT.709.
        config.setColorSpaceName(kCGColorSpaceSRGB);
        // Always on, so that it can be switched while recording without a gap.
        config.setCapturesAudio(true);
        config.setSampleRate(48_000);
        config.setChannelCount(2);
        config.setExcludesCurrentProcessAudio(true);
        config
    }
}

/// The filter and the part of the display to record, in points of that display.
fn make_filter(target: Target, keep: &[WindowId]) -> Result<(Retained<SCContentFilter>, CGRect)> {
    // The window server needs a moment to list a window that was just opened.
    for _ in 0..20 {
        let content = shareable_content()?;
        let windows: Vec<_> = unsafe { content.0.windows() }.iter().collect();
        let find = |id: WindowId| windows.iter().find(|w| unsafe { w.windowID() } == id).cloned();
        let kept: Vec<_> = keep.iter().filter_map(|id| find(*id)).collect();
        if kept.len() != keep.len() {
            std::thread::sleep(Duration::from_millis(50));
            continue;
        }
        let filter = SCContentFilter::alloc();
        if let Target::Window { id, frame } = target {
            let window = find(id).ok_or("the window is gone")?;
            let display = display_under(&content.0, frame)?;
            let shown: Vec<_> = std::iter::once(window).chain(kept).collect();
            let filter = unsafe {
                SCContentFilter::initWithDisplay_includingWindows(filter, &display, &NSArray::from_retained_slice(&shown))
            };
            return Ok((filter, relative(frame, unsafe { display.frame() })));
        }
        let (display, source) = match target {
            Target::Display(id) => {
                let display = unsafe { content.0.displays() }.iter().find(|d| unsafe { d.displayID() } == id);
                let display = display.ok_or("the display is gone")?;
                let size = unsafe { display.frame() }.size;
                (display, CGRect { origin: CGPoint { x: 0.0, y: 0.0 }, size })
            }
            Target::Region(rect) => {
                let display = display_under(&content.0, rect)?;
                let source = relative(rect, unsafe { display.frame() });
                (display, source)
            }
            Target::Window { .. } => unreachable!("handled above"),
        };
        let pid = std::process::id() as i32;
        let us: Vec<_> = unsafe { content.0.applications() }.iter().filter(|a| unsafe { a.processID() } == pid).collect();
        if us.is_empty() {
            // Going on would put the panel in the video.
            return Err("macOS does not list Boncuk's windows".into());
        }
        let filter = unsafe {
            SCContentFilter::initWithDisplay_excludingApplications_exceptingWindows(
                filter,
                &display,
                &NSArray::from_retained_slice(&us),
                &NSArray::from_retained_slice(&kept),
            )
        };
        return Ok((filter, source));
    }
    Err("the camera or picture window did not appear".into())
}

fn display_under(content: &SCShareableContent, rect: CGRect) -> Result<Retained<SCDisplay>> {
    let shared = |display: &SCDisplay| {
        let frame = unsafe { display.frame() };
        let side = |a: f64, al: f64, b: f64, bl: f64| ((a + al).min(b + bl) - a.max(b)).max(0.0);
        side(rect.origin.x, rect.size.width, frame.origin.x, frame.size.width)
            * side(rect.origin.y, rect.size.height, frame.origin.y, frame.size.height)
    };
    let displays = unsafe { content.displays() };
    let best = displays.iter().max_by(|a, b| shared(a).total_cmp(&shared(b))).ok_or("no display")?;
    if shared(&best) > 0.0 { Ok(best) } else { Err("this is outside every display".into()) }
}

/// `rect` in the display's own points, cut to what is on it.
fn relative(rect: CGRect, display: CGRect) -> CGRect {
    let x = (rect.origin.x - display.origin.x).max(0.0);
    let y = (rect.origin.y - display.origin.y).max(0.0);
    let right = (rect.origin.x + rect.size.width - display.origin.x).min(display.size.width);
    let bottom = (rect.origin.y + rect.size.height - display.origin.y).min(display.size.height);
    CGRect { origin: CGPoint { x, y }, size: CGSize { width: (right - x).max(2.0), height: (bottom - y).max(2.0) } }
}

pub(crate) fn shareable_content() -> Result<Shared<Retained<SCShareableContent>>> {
    let (tx, rx) = mpsc::channel();
    let done = RcBlock::new(move |content: *mut SCShareableContent, error: *mut NSError| {
        let _ = tx.send(match unsafe { Retained::retain(content) } {
            Some(content) => Ok(Shared(content)),
            None => Err(unsafe { error.as_ref() }.map_or("macOS did not list the windows".into(), text)),
        });
    });
    // Not only what is on screen: with the bead put away Boncuk shows nothing at the start,
    // but it must still be known to be left out of the picture later.
    unsafe {
        SCShareableContent::getShareableContentExcludingDesktopWindows_onScreenWindowsOnly_completionHandler(false, false, &done)
    };
    rx.recv_timeout(Duration::from_secs(10)).map_err(|_| "macOS did not list the windows")?
}

fn frame_status(sample: &CMSampleBuffer) -> Option<isize> {
    unsafe {
        let attachments = sample.sample_attachments_array(false)?;
        if attachments.count() == 0 {
            return None;
        }
        let first = attachments.value_at_index(0).cast::<CFDictionary>().as_ref()?;
        // The key is an NSString, which can be read as a CFString.
        let key: *const CFString = (SCStreamFrameInfoStatus as *const NSString).cast();
        first.value(key.cast()).cast::<CFNumber>().as_ref()?.as_isize()
    }
}
