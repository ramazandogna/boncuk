//! Records the screen into a session folder.
//!
//! Windows gives pictures of a whole display, and we cut out what was chosen. Our own
//! windows are marked so that Windows leaves them out; the camera and picture windows
//! are not marked. The file is written in fragments, so a crash loses only the last one.

use std::path::Path;
use std::sync::{Arc, Mutex, mpsc};
use std::thread::JoinHandle;
use std::time::Duration;

use boncuk_core::session::{PICTURE, SoundInput, Sounds, Track};
use boncuk_core::settings::{Quality, Resolution};
use boncuk_core::timeline::Timeline;
use boncuk_core::wav::Format;
use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use windows::Foundation::TypedEventHandler;
use windows::Graphics::Capture::*;
use windows::Graphics::DirectX::Direct3D11::IDirect3DDevice;
use windows::Graphics::DirectX::DirectXPixelFormat;
use windows::Graphics::SizeInt32;
use windows::Win32::Foundation::{HWND, LPARAM, RECT, TRUE};
use windows::Win32::Graphics::Direct3D11::*;
use windows::Win32::Graphics::Dxgi::Common::*;
use windows::Win32::Graphics::Dxgi::IDXGIDevice;
use windows::Win32::Graphics::Gdi::HMONITOR;
use windows::Win32::Media::MediaFoundation::*;
use windows::Win32::System::WinRT::Direct3D11::{CreateDirect3D11DeviceFromDXGIDevice, IDirect3DDxgiInterfaceAccess};
use windows::Win32::System::WinRT::Graphics::Capture::IGraphicsCaptureItemInterop;
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::{BOOL, GUID, Interface, factory};

use crate::Result;
use crate::gpu::Gpu;
use crate::media::{Output, TICKS, attributes, media_type, pair, sample};
use crate::microphone::Microphone;
use crate::shrink::{Coding, Rate};
use crate::view::{Rect, desks, pixels};
use crate::win::{Shared, now, ready, text};

/// A still screen sends no frames. The last one is written again this often, or
/// the file would stop growing and a crash could lose minutes.
const REPEAT_AFTER: f64 = 0.5;
const WIDEST_AT_120: f64 = 2560.0;
/// H.264, which every Windows can write and play, ends here.
const LARGEST: (f64, f64) = (4096.0, 2304.0);
/// A sample that is written again keeps the first one, and so its picture, under this name.
const ORIGINAL: GUID = GUID::from_u128(0x6f0c0d52_3e0b_4b8f_9b53_9f1b0c9d7a11);

pub type WindowId = u32;

/// What to record, in points as `view` counts them.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Target {
    Display(u32),
    /// What is on the screen where the window is.
    Window { id: WindowId, frame: Rect },
    Region(Rect),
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
    sink: Arc<Sink>,
    sounds: Option<Sounds>,
    input: Option<SoundInput>,
    microphone: Option<Microphone>,
    computer: Mutex<Option<cpal::Stream>>,
    options: Options,
    knock: mpsc::Sender<Knock>,
    worker: Option<JoinHandle<()>>,
    on_error: Arc<dyn Fn(String) + Send + Sync>,
}

/// What wakes the thread that takes the pictures.
enum Knock {
    Frame,
    Place(Place),
    Stop,
}

/// Shared with the threads of the picture and the sounds.
struct Sink {
    output: Output,
    track: u32,
    length: i64,
    state: Mutex<State>,
    /// Our windows that belong in the picture.
    keep: Mutex<Vec<WindowId>>,
    sounds: Mutex<Option<SoundInput>>,
    on_error: Arc<dyn Fn(String) + Send + Sync>,
}

#[derive(Default)]
struct State {
    timeline: Timeline,
    image: Option<Shared<IMFSample>>,
    /// The newest frame and its place. It is written when the next one comes, because the
    /// file counts time by how long each frame lasts.
    held: Option<(Shared<IMFSample>, f64)>,
    /// Place of the newest frame.
    last: Option<f64>,
    finished: bool,
}

impl Sink {
    fn fail(&self, state: &mut State, error: String) {
        if !std::mem::replace(&mut state.finished, true) {
            (self.on_error)(error);
        }
    }

    /// Puts the current image at `place`. Times must grow, so an older one is skipped.
    fn write_frame(&self, state: &mut State, place: f64) {
        let Some(image) = &state.image else { return };
        if state.finished || state.last.is_some_and(|last| place <= last) {
            return;
        }
        let next = (Shared(image.0.clone()), place);
        state.last = Some(place);
        if let Some(before) = state.held.replace(next)
            && let Err(error) = self.write_held(before, ticks(place))
        {
            self.fail(state, error);
        }
    }

    /// Writes a frame that is seen until `end`.
    fn write_held(&self, (image, place): (Shared<IMFSample>, f64), end: i64) -> Result<()> {
        let start = ticks(place);
        self.output.write(self.track, &again(&image.0, start, (end - start).max(1))?)
    }

    fn sound(&self, track: Track, samples: &[f32], format: Format, time: f64) {
        let Some(place) = self.state.lock().unwrap().timeline.place(time) else { return };
        if let Some(input) = &*self.sounds.lock().unwrap() {
            input.add(track, format, place, samples.to_vec());
        }
    }
}

fn ticks(seconds: f64) -> i64 {
    (seconds * TICKS) as i64
}

/// The same picture at another time.
fn again(original: &IMFSample, time: i64, length: i64) -> Result<IMFSample> {
    unsafe {
        let made = MFCreateSample().map_err(text)?;
        made.AddBuffer(&original.GetBufferByIndex(0).map_err(text)?).map_err(text)?;
        // The place of the picture is used again only when nobody needs it any more.
        made.SetUnknown(&ORIGINAL, original).map_err(text)?;
        made.SetSampleTime(time).map_err(text)?;
        made.SetSampleDuration(length).map_err(text)?;
        Ok(made)
    }
}

impl Recording {
    /// `keep` are our windows that belong in the picture. `on_error` is called when
    /// the recording cannot go on; what was recorded can still be finished.
    pub fn start(
        folder: &Path,
        options: Options,
        keep: &[WindowId],
        on_error: impl Fn(String) + Send + Sync + 'static,
    ) -> Result<Self> {
        ready()?;
        let on_error: Arc<dyn Fn(String) + Send + Sync> = Arc::new(on_error);
        let place = Place::of(options.target, keep)?;
        let size = size_of(&options, place.width(), place.height());

        std::fs::create_dir_all(folder).map_err(|e| e.to_string())?;
        let gpu = Gpu::open()?;
        let turner = Turner::new(&gpu, size)?;
        let output = Output::create(&folder.join(PICTURE), turner.is_fast().then_some(&gpu), true)?;
        let quality = match options.quality {
            Quality::Best => 0.85,
            Quality::High => 0.72,
            Quality::Balanced => 0.6,
        };
        let frames = options.frame_rate.max(1) as f64;
        let coding = Coding {
            width: size.0,
            height: size.1,
            frames,
            old_codec: true,
            rate: Rate::Quality(quality),
            rotation: 0,
            whole_every: 2.0,
        };
        let track = coding.add_to(&output)?;
        output.start()?;
        let error = on_error.clone();
        let sounds = Sounds::create(folder, move |e| error(e))?;
        let sink = Arc::new(Sink {
            output,
            track,
            length: (TICKS / frames) as i64,
            state: Mutex::default(),
            keep: Mutex::new(keep.to_vec()),
            sounds: Mutex::new(Some(sounds.input())),
            on_error: on_error.clone(),
        });
        hide_ours(keep)?;
        bring_forward(options.target, keep);

        let (knock, knocks) = mpsc::channel();
        let (told, answer) = mpsc::channel();
        let worker = {
            let (sink, knock, cursor) = (sink.clone(), knock.clone(), options.show_cursor);
            std::thread::spawn(move || {
                let eye = ready().and_then(|()| Eye::open(&gpu, place, cursor, knock.clone()));
                match eye {
                    Ok(eye) => {
                        let _ = told.send(Ok(()));
                        take_pictures(&sink, &gpu, turner, eye, &knocks, &knock, 1.0 / frames, cursor);
                    }
                    Err(error) => {
                        let _ = told.send(Err(error));
                    }
                }
            })
        };
        let input = sounds.input();
        let mut recording = Self {
            sink,
            sounds: Some(sounds),
            input: Some(input),
            microphone: None,
            computer: Mutex::default(),
            options: Options { use_microphone: false, ..options.clone() },
            knock,
            worker: Some(worker),
            on_error,
        };
        // From here on dropping the recording cleans up.
        answer.recv_timeout(Duration::from_secs(10)).map_err(|_| "Windows did not show the screen")??;
        recording.set_mac_sound(options.use_mac_sound);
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
            self.end_sound(Track::Microphone);
            return Ok(());
        }
        let sink = self.sink.clone();
        let on_error = self.on_error.clone();
        self.microphone = Some(Microphone::open(
            self.options.microphone.as_deref(),
            move |samples, format, time| sink.sound(Track::Microphone, samples, format, time),
            move |e| on_error(e),
        )?);
        Ok(())
    }

    /// The sound of the computer. Without loudspeakers there is none, and the recording
    /// goes on.
    pub fn set_mac_sound(&self, on: bool) {
        let mut computer = self.computer.lock().unwrap();
        *computer = None;
        if !on {
            return self.end_sound(Track::Mac);
        }
        match listen(self.sink.clone()) {
            Ok(stream) => *computer = Some(stream),
            Err(error) => eprintln!("the sound of the computer is not recorded: {error}"),
        }
    }

    /// Changes which of our windows are in the picture.
    pub fn set_windows(&self, keep: &[WindowId]) -> Result<()> {
        let before = std::mem::replace(&mut *self.sink.keep.lock().unwrap(), keep.to_vec());
        hide_ours(keep)?;
        if before.is_empty() != keep.is_empty() && matches!(self.options.target, Target::Window { .. }) {
            bring_forward(self.options.target, keep);
            let _ = self.knock.send(Knock::Place(Place::of(self.options.target, keep)?));
        }
        Ok(())
    }

    /// Keeps a recorded window in view after it was moved.
    pub fn follow(&mut self, frame: Rect) -> Result<()> {
        let Target::Window { id, frame: old } = self.options.target else { return Ok(()) };
        if old == frame {
            return Ok(());
        }
        self.options.target = Target::Window { id, frame };
        let keep = self.sink.keep.lock().unwrap().clone();
        let _ = self.knock.send(Knock::Place(Place::of(self.options.target, &keep)?));
        Ok(())
    }

    pub fn target(&self) -> Target {
        self.options.target
    }

    /// Closes every file. The folder can be finished after this.
    pub fn stop(mut self) -> Result<()> {
        ready()?;
        let end = now();
        self.microphone = None;
        self.computer.lock().unwrap().take();
        self.end_worker();
        let started = {
            let mut state = self.sink.state.lock().unwrap();
            if let Some(place) = state.timeline.place(end) {
                self.sink.write_frame(&mut state, place);
            }
            if let Some(last) = state.held.take() {
                let end = ticks(last.1) + self.sink.length;
                if let Err(error) = self.sink.write_held(last, end) {
                    self.sink.fail(&mut state, error);
                }
            }
            state.finished = true;
            state.image = None;
            state.timeline.is_started()
        };
        self.sink.sounds.lock().unwrap().take();
        // Sound first: it is written even if the picture cannot be closed.
        self.input = None;
        let sounds = self.sounds.take().map_or(Ok(()), Sounds::finish);
        if !started {
            return Err("nothing was recorded".into());
        }
        self.sink.output.finish().and(sounds)
    }

    fn end_sound(&self, track: Track) {
        if let Some(input) = &self.input {
            input.end(track);
        }
    }

    fn end_worker(&mut self) {
        let _ = self.knock.send(Knock::Stop);
        if let Some(worker) = self.worker.take() {
            let _ = worker.join();
        }
        show_ours();
    }
}

impl Drop for Recording {
    fn drop(&mut self) {
        self.end_worker();
    }
}

fn listen(sink: Arc<Sink>) -> Result<cpal::Stream> {
    let device = cpal::default_host().default_output_device().ok_or("no loudspeakers")?;
    let config = device.default_output_config().map_err(|e| e.to_string())?;
    if config.sample_format() != cpal::SampleFormat::F32 {
        return Err(format!("the loudspeakers take {} samples", config.sample_format()));
    }
    let format = Format { rate: config.sample_rate(), channels: config.channels() };
    let stream = device
        .build_input_stream(
            config.into(),
            move |samples: &[f32], info: &cpal::InputCallbackInfo| {
                sink.sound(Track::Mac, samples, format, info.timestamp().capture.as_nanos() as f64 / 1e9);
            },
            |error| eprintln!("the sound of the computer: {error}"),
            None,
        )
        .map_err(|e| e.to_string())?;
    stream.play().map_err(|e| e.to_string())?;
    Ok(stream)
}

/// A part of a display, in its own pixels.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Place {
    display: u32,
    part: RECT,
    /// The window that can be recorded by itself, whatever lies over it.
    window: Option<u32>,
}

impl Place {
    /// The camera and the picture in `keep` lie over the window, so with them the place of
    /// the window on the display is recorded.
    fn of(target: Target, keep: &[WindowId]) -> Result<Self> {
        let window = match target {
            Target::Window { id, .. } if keep.is_empty() => Some(id),
            _ => None,
        };
        let whole = |r: RECT| RECT { left: 0, top: 0, right: r.right - r.left, bottom: r.bottom - r.top };
        let frame = match target {
            Target::Display(id) => {
                let desk = desks().into_iter().find(|d| d.id == id).ok_or("the display is gone")?;
                return Ok(Self { display: id, part: whole(desk.pixels()), window });
            }
            Target::Window { frame, .. } | Target::Region(frame) => frame,
        };
        let (desk, r) = pixels(frame).ok_or("no display")?;
        let all = desk.pixels();
        let part = RECT {
            left: (r.left - all.left).max(0),
            top: (r.top - all.top).max(0),
            right: (r.right - all.left).min(all.right - all.left),
            bottom: (r.bottom - all.top).min(all.bottom - all.top),
        };
        if part.right - part.left < 2 || part.bottom - part.top < 2 {
            return Err("this is outside every display".into());
        }
        Ok(Self { display: desk.id, part, window })
    }

    fn width(&self) -> u32 {
        (self.part.right - self.part.left) as u32
    }

    fn height(&self) -> u32 {
        (self.part.bottom - self.part.top) as u32
    }
}

fn size_of(options: &Options, width: u32, height: u32) -> (u32, u32) {
    let (mut width, mut height) = options.resolution.fit(width as f64, height as f64);
    let widest = if options.frame_rate == 120 { WIDEST_AT_120 } else { LARGEST.0 };
    let k = (widest / width).min(LARGEST.1 / height).min(1.0);
    (width, height) = (width * k, height * k);
    // Encoders want even sizes, and some do not take very small ones.
    let even = |v: f64| ((v / 2.0).round() as u32 * 2).max(64);
    (even(width), even(height))
}

/// What lies over the window would be recorded with it, unless the window is recorded by itself.
fn bring_forward(target: Target, keep: &[WindowId]) {
    if let (Target::Window { id, .. }, false) = (target, keep.is_empty()) {
        let _ = unsafe { SetForegroundWindow(HWND(id as i32 as isize as *mut _)) };
    }
}

/// The pictures of one display or one window as Windows gives them.
struct Eye {
    place: Place,
    /// It sees the window of the place and nothing else.
    alone: bool,
    device: IDirect3DDevice,
    pool: Direct3D11CaptureFramePool,
    session: GraphicsCaptureSession,
    size: SizeInt32,
}

impl Eye {
    fn open(gpu: &Gpu, place: Place, cursor: bool, knock: mpsc::Sender<Knock>) -> Result<Self> {
        let make = || unsafe {
            let chip: IDXGIDevice = gpu.device.cast()?;
            let device: IDirect3DDevice = CreateDirect3D11DeviceFromDXGIDevice(&chip)?.cast()?;
            let interop = factory::<GraphicsCaptureItem, IGraphicsCaptureItemInterop>()?;
            let monitor = HMONITOR(place.display as i32 as isize as *mut _);
            // Some windows do not let themselves be recorded. Then their place is.
            let window = place.window.map(|id| HWND(id as i32 as isize as *mut _));
            let window = window.and_then(|w| interop.CreateForWindow::<GraphicsCaptureItem>(w).ok());
            let alone = window.is_some();
            let item = window.map_or_else(|| interop.CreateForMonitor::<GraphicsCaptureItem>(monitor), Ok)?;
            let size = item.Size()?;
            let form = DirectXPixelFormat::B8G8R8A8UIntNormalized;
            let pool = Direct3D11CaptureFramePool::CreateFreeThreaded(&device, form, 2, size)?;
            pool.FrameArrived(&TypedEventHandler::new(move |_, _| {
                let _ = knock.send(Knock::Frame);
                Ok(())
            }))?;
            let session = pool.CreateCaptureSession(&item)?;
            let _ = session.SetIsCursorCaptureEnabled(cursor);
            // Windows 11 can leave out the yellow line around the screen.
            let _ = session.SetIsBorderRequired(false);
            session.StartCapture()?;
            windows::core::Result::Ok(Self { place, alone, device, pool, session, size })
        };
        make().map_err(text)
    }

    /// Whether another place needs no other pictures than these.
    fn sees(&self, place: Place) -> bool {
        place.window == self.place.window && (self.alone || place.display == self.place.display)
    }

    /// The part of a picture that is wanted.
    fn part(&self, texture: &ID3D11Texture2D) -> RECT {
        if !self.alone {
            return self.place.part;
        }
        // The first picture of a window that grew still has the old size.
        let mut about = D3D11_TEXTURE2D_DESC::default();
        unsafe { texture.GetDesc(&mut about) };
        let least = |a: i32, b: u32| a.min(b as i32).max(2);
        RECT { left: 0, top: 0, right: least(self.size.Width, about.Width), bottom: least(self.size.Height, about.Height) }
    }

    /// The newest picture and its time.
    fn look(&mut self) -> Option<(ID3D11Texture2D, Direct3D11CaptureFrame, f64)> {
        let mut newest = None;
        while let Ok(frame) = self.pool.TryGetNextFrame() {
            newest = Some(frame);
        }
        let frame = newest?;
        let size = frame.ContentSize().ok()?;
        if size != self.size && size.Width > 0 && size.Height > 0 {
            // The display has another resolution now, or the window another size.
            self.size = size;
            let _ = self.pool.Recreate(&self.device, DirectXPixelFormat::B8G8R8A8UIntNormalized, 2, size);
        }
        let time = frame.SystemRelativeTime().ok()?.Duration as f64 / TICKS;
        let access: IDirect3DDxgiInterfaceAccess = frame.Surface().ok()?.cast().ok()?;
        let texture = unsafe { access.GetInterface::<ID3D11Texture2D>() }.ok()?;
        Some((texture, frame, time))
    }
}

impl Drop for Eye {
    fn drop(&mut self) {
        let _ = self.session.Close();
        let _ = self.pool.Close();
    }
}

#[allow(clippy::too_many_arguments)]
fn take_pictures(
    sink: &Sink,
    gpu: &Gpu,
    mut turner: Turner,
    mut eye: Eye,
    knocks: &mpsc::Receiver<Knock>,
    knock: &mpsc::Sender<Knock>,
    each: f64,
    cursor: bool,
) {
    let mut checked = now();
    loop {
        // Everything that has come since, at once.
        let first = knocks.recv_timeout(Duration::from_secs_f64(REPEAT_AFTER));
        let mut fresh = false;
        for knocked in first.into_iter().chain(knocks.try_iter()) {
            match knocked {
                Knock::Frame => fresh = true,
                Knock::Stop => return,
                Knock::Place(place) if eye.sees(place) => eye.place = place,
                Knock::Place(place) => match Eye::open(gpu, place, cursor, knock.clone()) {
                    Ok(other) => eye = other,
                    Err(error) => eprintln!("the window cannot be seen: {error}"),
                },
            }
        }
        let time = now();
        if time - checked > 1.0 {
            // A window of ours that has opened since must stay out too.
            checked = time;
            let _ = hide_ours(&sink.keep.lock().unwrap());
        }
        {
            // A fast display gives more pictures than were asked for.
            let state = sink.state.lock().unwrap();
            if let (true, Some(last), Some(place)) = (fresh, state.last, state.timeline.place(time))
                && place - last < each * 0.75
            {
                drop(state);
                std::thread::sleep(Duration::from_secs_f64((each * 0.75 - (place - last)).max(0.0)));
            }
        }
        let seen = if fresh { eye.look() } else { None };
        let mut place = None;
        if let Some((texture, _frame, time)) = seen {
            match turner.turn(gpu, &texture, eye.part(&texture)) {
                Ok(Some(image)) => {
                    let mut state = sink.state.lock().unwrap();
                    state.timeline.start(time);
                    state.image = Some(Shared(image));
                    place = Some(time);
                }
                // The encoder still holds every picture. The next one shows what is newer.
                Ok(None) => {}
                Err(error) => {
                    let mut state = sink.state.lock().unwrap();
                    sink.fail(&mut state, error);
                    return;
                }
            }
        }
        let mut state = sink.state.lock().unwrap();
        let is_new = place.is_some();
        let time = place.unwrap_or_else(now);
        if let Some(place) = state.timeline.place(time)
            && (is_new || state.last.is_none_or(|last| place - last >= REPEAT_AFTER))
        {
            sink.write_frame(&mut state, place);
        }
        if state.finished {
            return;
        }
    }
}

// From the picture of the display to what encoders take

enum Turner {
    /// The chip does it, and the picture never leaves it.
    Fast(Box<Fast>),
    Slow { size: (u32, u32), copy: Option<(ID3D11Texture2D, D3D11_TEXTURE2D_DESC)> },
}

struct Fast {
    size: (u32, u32),
    video: ID3D11VideoDevice,
    context: ID3D11VideoContext,
    pictures: IMFVideoSampleAllocatorEx,
    /// Made for the size of the display.
    way: Option<((u32, u32), ID3D11VideoProcessorEnumerator, ID3D11VideoProcessor)>,
}

// SAFETY: made on one thread and then used only on another one, with a protected context.
unsafe impl Send for Turner {}

impl Turner {
    fn new(gpu: &Gpu, size: (u32, u32)) -> Result<Self> {
        let slow = Self::Slow { size, copy: None };
        if !gpu.video {
            return Ok(slow);
        }
        Ok(Fast::new(gpu, size).map_or(slow, |fast| Self::Fast(Box::new(fast))))
    }

    fn is_fast(&self) -> bool {
        matches!(self, Self::Fast(_))
    }

    /// `None` when there is no free place for another picture.
    fn turn(&mut self, gpu: &Gpu, texture: &ID3D11Texture2D, part: RECT) -> Result<Option<IMFSample>> {
        let mut about = D3D11_TEXTURE2D_DESC::default();
        unsafe { texture.GetDesc(&mut about) };
        let part = RECT { right: part.right.min(about.Width as i32), bottom: part.bottom.min(about.Height as i32), ..part };
        if part.right - part.left < 2 || part.bottom - part.top < 2 {
            return Ok(None);
        }
        match self {
            Self::Fast(fast) => fast.turn(texture, (about.Width, about.Height), part),
            Self::Slow { size, copy } => {
                let same = |old: &D3D11_TEXTURE2D_DESC| (old.Width, old.Height) == (about.Width, about.Height);
                if !copy.as_ref().is_some_and(|(_, old)| same(old)) {
                    let wanted = D3D11_TEXTURE2D_DESC {
                        Width: about.Width,
                        Height: about.Height,
                        MipLevels: 1,
                        ArraySize: 1,
                        Format: DXGI_FORMAT_B8G8R8A8_UNORM,
                        SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 },
                        Usage: D3D11_USAGE_STAGING,
                        CPUAccessFlags: D3D11_CPU_ACCESS_READ.0 as u32,
                        ..Default::default()
                    };
                    let mut made = None;
                    unsafe { gpu.device.CreateTexture2D(&wanted, None, Some(&mut made)) }.map_err(text)?;
                    *copy = made.map(|made| (made, wanted));
                }
                let (copy, _) = copy.as_ref().ok_or("no memory for a picture")?;
                unsafe {
                    gpu.context.CopyResource(copy, texture);
                    let mut seen = D3D11_MAPPED_SUBRESOURCE::default();
                    gpu.context.Map(copy, 0, D3D11_MAP_READ, 0, Some(&mut seen)).map_err(text)?;
                    let bytes =
                        std::slice::from_raw_parts(seen.pData as *const u8, seen.RowPitch as usize * about.Height as usize);
                    let made = to_nv12(bytes, seen.RowPitch as usize, part, *size);
                    gpu.context.Unmap(copy, 0);
                    sample(&made, 0, 0).map(Some)
                }
            }
        }
    }
}

/// The largest box of this shape in the middle of the output.
fn inside(part: RECT, (width, height): (u32, u32)) -> RECT {
    let (w, h) = ((part.right - part.left) as f64, (part.bottom - part.top) as f64);
    let k = (width as f64 / w).min(height as f64 / h);
    // A line or two at the edge comes from rounding. It is filled rather than left black.
    let fill = |v: f64, all: u32| if (all as f64 - v).abs() <= 4.0 { all as i32 } else { v.round() as i32 & !1 };
    let (w, h) = (fill(w * k, width), fill(h * k, height));
    let (left, top) = (((width as i32 - w) / 2) & !1, ((height as i32 - h) / 2) & !1);
    RECT { left, top, right: left + w, bottom: top + h }
}

impl Fast {
    fn new(gpu: &Gpu, size: (u32, u32)) -> Result<Self> {
        unsafe {
            let mut made = None;
            MFCreateVideoSampleAllocatorEx(&IMFVideoSampleAllocatorEx::IID, (&raw mut made).cast()).map_err(text)?;
            let pictures: IMFVideoSampleAllocatorEx = made.ok_or("no memory for pictures")?;
            pictures.SetDirectXManager(&gpu.manager()?.0).map_err(text)?;
            let kind = media_type(MFMediaType_Video, MFVideoFormat_NV12)?;
            kind.SetUINT64(&MF_MT_FRAME_SIZE, pair(size.0, size.1)).map_err(text)?;
            kind.SetUINT32(&MF_MT_INTERLACE_MODE, MFVideoInterlace_Progressive.0 as u32).map_err(text)?;
            let how = attributes(2)?;
            how.SetUINT32(&MF_SA_D3D11_BINDFLAGS, D3D11_BIND_RENDER_TARGET.0 as u32).map_err(text)?;
            how.SetUINT32(&MF_SA_D3D11_USAGE, D3D11_USAGE_DEFAULT.0 as u32).map_err(text)?;
            pictures.InitializeSampleAllocatorEx(4, 16, &how, &kind).map_err(text)?;
            let video: ID3D11VideoDevice = gpu.device.cast().map_err(text)?;
            let fast = Self { size, video, context: gpu.context.cast().map_err(text)?, pictures, way: None };
            // Not every chip that calls itself able can write this form.
            let forms = fast.make_way(size)?.0.CheckVideoProcessorFormat(DXGI_FORMAT_NV12).map_err(text)?;
            if forms & D3D11_VIDEO_PROCESSOR_FORMAT_SUPPORT_OUTPUT.0 as u32 == 0 {
                return Err("this chip cannot do it".into());
            }
            Ok(fast)
        }
    }

    fn make_way(&self, (width, height): (u32, u32)) -> Result<(ID3D11VideoProcessorEnumerator, ID3D11VideoProcessor)> {
        let rate = DXGI_RATIONAL { Numerator: 60, Denominator: 1 };
        let about = D3D11_VIDEO_PROCESSOR_CONTENT_DESC {
            InputFrameFormat: D3D11_VIDEO_FRAME_FORMAT_PROGRESSIVE,
            InputFrameRate: rate,
            InputWidth: width,
            InputHeight: height,
            OutputFrameRate: rate,
            OutputWidth: self.size.0,
            OutputHeight: self.size.1,
            Usage: D3D11_VIDEO_USAGE_OPTIMAL_QUALITY,
        };
        unsafe {
            let list = self.video.CreateVideoProcessorEnumerator(&about).map_err(text)?;
            let way = self.video.CreateVideoProcessor(&list, 0).map_err(text)?;
            Ok((list, way))
        }
    }

    fn turn(&mut self, texture: &ID3D11Texture2D, from: (u32, u32), part: RECT) -> Result<Option<IMFSample>> {
        if self.way.as_ref().is_none_or(|(size, ..)| *size != from) {
            let (list, way) = self.make_way(from)?;
            unsafe {
                // Full range RGB in, the small range of BT.709 video out.
                let full = D3D11_VIDEO_PROCESSOR_COLOR_SPACE::default();
                let video = D3D11_VIDEO_PROCESSOR_COLOR_SPACE { _bitfield: 1 << 2 | 1 << 4 };
                self.context.VideoProcessorSetStreamColorSpace(&way, 0, &full);
                self.context.VideoProcessorSetOutputColorSpace(&way, &video);
                self.context.VideoProcessorSetStreamAutoProcessingMode(&way, 0, false);
            }
            self.way = Some((from, list, way));
        }
        let (_, list, way) = self.way.as_ref().expect("just made");
        unsafe {
            let sample = match self.pictures.AllocateSample() {
                Ok(sample) => sample,
                Err(e) if e.code() == MF_E_SAMPLEALLOCATOR_EMPTY => return Ok(None),
                Err(e) => return Err(text(e)),
            };
            let buffer: IMFDXGIBuffer = sample.GetBufferByIndex(0).map_err(text)?.cast().map_err(text)?;
            let mut target: Option<ID3D11Texture2D> = None;
            buffer.GetResource(&ID3D11Texture2D::IID, (&raw mut target).cast()).map_err(text)?;
            let target = target.ok_or("no picture")?;
            let layer = buffer.GetSubresourceIndex().map_err(text)?;

            let mut input = None;
            let about = D3D11_VIDEO_PROCESSOR_INPUT_VIEW_DESC {
                ViewDimension: D3D11_VPIV_DIMENSION_TEXTURE2D,
                ..Default::default()
            };
            self.video.CreateVideoProcessorInputView(texture, list, &about, Some(&mut input)).map_err(text)?;
            let mut output = None;
            let mut about = D3D11_VIDEO_PROCESSOR_OUTPUT_VIEW_DESC { ViewDimension: D3D11_VPOV_DIMENSION_TEXTURE2D, ..Default::default() };
            if layer > 0 {
                about.ViewDimension = D3D11_VPOV_DIMENSION_TEXTURE2DARRAY;
                about.Anonymous.Texture2DArray = D3D11_TEX2D_ARRAY_VPOV { MipSlice: 0, FirstArraySlice: layer, ArraySize: 1 };
            }
            self.video.CreateVideoProcessorOutputView(&target, list, &about, Some(&mut output)).map_err(text)?;
            let output = output.ok_or("no picture")?;
            self.context.VideoProcessorSetStreamSourceRect(way, 0, true, Some(&part));
            self.context.VideoProcessorSetStreamDestRect(way, 0, true, Some(&inside(part, self.size)));
            let mut stream = D3D11_VIDEO_PROCESSOR_STREAM {
                Enable: TRUE,
                pInputSurface: std::mem::ManuallyDrop::new(input),
                ..Default::default()
            };
            let done = self.context.VideoProcessorBlt(way, &output, 0, std::slice::from_ref(&stream));
            std::mem::ManuallyDrop::drop(&mut stream.pInputSurface);
            done.map_err(text)?;
            let flat: IMFMediaBuffer = buffer.cast().map_err(text)?;
            let length = flat.cast::<IMF2DBuffer>().and_then(|b| b.GetContiguousLength()).map_err(text)?;
            flat.SetCurrentLength(length).map_err(text)?;
            Ok(Some(sample))
        }
    }
}

/// The same without a chip: BGRA of the display to the brightness and the colours of BT.709.
fn to_nv12(bytes: &[u8], pitch: usize, part: RECT, size: (u32, u32)) -> Vec<u8> {
    let (width, height) = (size.0 as usize, size.1 as usize);
    let to = inside(part, size);
    let (to_x, to_y) = (to.left as usize..to.right as usize, to.top as usize..to.bottom as usize);
    let (w, h) = ((part.right - part.left) as usize, (part.bottom - part.top) as usize);
    let mut out = vec![16u8; width * height];
    out.resize(width * height * 3 / 2, 128);
    let (light, tint) = out.split_at_mut(width * height);
    let from_x: Vec<usize> = to_x.clone().map(|x| (part.left as usize + (x - to_x.start) * w / to_x.len()) * 4).collect();
    let line = |y: usize| {
        let at = (part.top as usize + (y - to_y.start) * h / to_y.len()) * pitch;
        &bytes[at..(at + pitch).min(bytes.len())]
    };
    for y in to_y.clone() {
        let from = line(y);
        for (to, x) in light[y * width + to_x.start..].iter_mut().zip(&from_x) {
            let (b, g, r) = (from[*x] as u32, from[*x + 1] as u32, from[*x + 2] as u32);
            *to = (16 + ((47 * r + 157 * g + 16 * b + 128) >> 8)) as u8;
        }
        if y % 2 == 0 {
            for (to, x) in tint[y / 2 * width + to_x.start..].chunks_exact_mut(2).zip(from_x.iter().step_by(2)) {
                let (b, g, r) = (from[*x] as i32, from[*x + 1] as i32, from[*x + 2] as i32);
                to[0] = (128 + ((-26 * r - 87 * g + 112 * b + 128) >> 8)) as u8;
                to[1] = (128 + ((112 * r - 102 * g - 10 * b + 128) >> 8)) as u8;
            }
        }
    }
    out
}

// Our own windows

/// Leaves our windows out of every picture of the screen, except those in `keep`.
fn hide_ours(keep: &[WindowId]) -> Result<()> {
    let mut failed = false;
    for window in ours() {
        let wanted = if keep.contains(&(window.0 as usize as u32)) { WDA_NONE } else { WDA_EXCLUDEFROMCAPTURE };
        let mut now = 0;
        let known = unsafe { GetWindowDisplayAffinity(window, &mut now) }.is_ok();
        if (!known || now != wanted.0) && unsafe { SetWindowDisplayAffinity(window, wanted) }.is_err() {
            failed |= unsafe { IsWindowVisible(window) }.as_bool();
        }
    }
    // Going on would put the panel in the video.
    if failed { Err("Windows cannot leave Boncuk's windows out. It needs Windows 10 version 2004 or later".into()) } else { Ok(()) }
}

fn show_ours() {
    for window in ours() {
        let _ = unsafe { SetWindowDisplayAffinity(window, WDA_NONE) };
    }
}

fn ours() -> Vec<HWND> {
    unsafe extern "system" fn each(window: HWND, found: LPARAM) -> BOOL {
        let mut owner = 0;
        unsafe { GetWindowThreadProcessId(window, Some(&mut owner)) };
        if owner == std::process::id() {
            // SAFETY: the list below lives until the call returns.
            unsafe { &mut *(found.0 as *mut Vec<HWND>) }.push(window);
        }
        TRUE
    }
    let mut found = Vec::new();
    let _ = unsafe { EnumWindows(Some(each), LPARAM(&raw mut found as isize)) };
    found
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn colours_without_a_chip_are_those_of_video() {
        // Two pixels of white over two of blue.
        let bytes: Vec<u8> = [[255, 255, 255, 255u8]; 4].into_iter().chain([[255, 0, 0, 255]; 4]).flatten().collect();
        let part = RECT { left: 0, top: 0, right: 4, bottom: 2 };
        let out = to_nv12(&bytes, 16, part, (4, 2));
        assert!(out[..4].iter().all(|y| *y >= 234), "{out:?}");
        assert!(out[4..8].iter().all(|y| (30..=34).contains(y)), "{out:?}");
        assert_eq!(out.len(), 12);
    }

    #[test]
    fn a_window_that_changed_its_shape_stays_in_the_middle() {
        let r = inside(RECT { left: 10, top: 10, right: 110, bottom: 110 }, (400, 200));
        assert_eq!((r.left, r.top, r.right, r.bottom), (100, 0, 300, 200));
    }
}
