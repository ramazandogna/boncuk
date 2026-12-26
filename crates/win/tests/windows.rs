//! Tries everything that Windows does for us on a real Windows, with its real screen,
//! encoders and clipboard. Run it with one thread: there is one screen and one clipboard.
#![cfg(windows)]

use std::path::{Path, PathBuf};
use std::sync::{Arc, LazyLock, Mutex, mpsc};
use std::time::Duration;

use boncuk_core::audio::Polish;
use boncuk_core::clips::Copied;
use boncuk_core::session;
use boncuk_core::settings::{Loudness, Noise, Quality, Resolution};
use boncuk_core::wav::{Format, Reader, Writer};
use boncuk_win::capture::{Options, Recording, Target};
use boncuk_win::paint::{Canvas, color, round};
use boncuk_win::picture::{self, Image, Kind};
use boncuk_win::render::{Choice, Codec, Goal, Plan, Sound};
use boncuk_win::shrink::{self, Level};
use boncuk_win::view::{Desk, Main, Sheet, rect};
use boncuk_win::{clipboard, media, system};
use windows::Win32::Foundation::RECT;
use windows::Win32::UI::WindowsAndMessaging::{DispatchMessageW, FindWindowW, GetWindowRect, MSG, PM_REMOVE, PeekMessageW};
use windows::core::PCWSTR;

/// Runs a test on the one thread that owns the windows. Every test gets a thread of its own.
fn on_main(run: impl FnOnce() + Send + 'static) {
    type Job = (Box<dyn FnOnce() + Send>, mpsc::Sender<std::thread::Result<()>>);
    static MAIN: LazyLock<Mutex<mpsc::Sender<Job>>> = LazyLock::new(|| {
        let (jobs, todo) = mpsc::channel::<Job>();
        std::thread::spawn(move || {
            for (run, done) in todo {
                let _ = done.send(std::panic::catch_unwind(std::panic::AssertUnwindSafe(run)));
            }
        });
        Mutex::new(jobs)
    });
    let (done, answer) = mpsc::channel();
    MAIN.lock().unwrap().send((Box::new(run), done)).unwrap();
    if let Err(panic) = answer.recv().unwrap() {
        std::panic::resume_unwind(panic);
    }
}

/// Windows need their messages, or they do not draw.
fn wait(seconds: f64, mut each: impl FnMut(f64)) {
    let start = std::time::Instant::now();
    while start.elapsed().as_secs_f64() < seconds {
        let mut message = MSG::default();
        while unsafe { PeekMessageW(&mut message, None, 0, 0, PM_REMOVE) }.as_bool() {
            unsafe { DispatchMessageW(&message) };
        }
        each(start.elapsed().as_secs_f64());
        std::thread::sleep(Duration::from_millis(12));
    }
}

fn block(sheet: &Sheet, desk: &Desk, x: f64, y: f64, tint: u32) {
    let mut canvas = Canvas::new(x, y, 160.0, 160.0, desk.scale);
    canvas.fill(&round(x, y, 160.0, 160.0, 0.0), color(tint, 1.0));
    sheet.draw(desk, &canvas);
}

fn plain() -> Polish {
    Polish { noise: Noise::Off, loudness: Loudness::Untouched, soften_plosives: false }
}

fn tone(path: &Path, seconds: f64) {
    let format = Format { rate: 48_000, channels: 1 };
    let mut out = Writer::create(path, format).unwrap();
    let samples: Vec<f32> = (0..(seconds * 48_000.0) as usize).map(|i| (i as f32 * 0.0576).sin() * 0.4).collect();
    out.write(&samples).unwrap();
    out.finish().unwrap();
}

fn colour_at(path: &Path, x: f64, y: f64) -> (u8, u8, u8) {
    let jpeg = picture::thumbnail(path, 192).unwrap();
    let image = picture::decode(&jpeg).unwrap();
    let (px, py) = ((x * image.width as f64) as usize, (y * image.height as f64) as usize);
    let p = &image.bytes[(py * image.width as usize + px) * 4..];
    (p[2], p[1], p[0])
}

/// Records four seconds with a pause: a red window that belongs in the picture moves, and
/// a green one that is ours must not be seen.
fn record(folder: &Path) -> PathBuf {
    let main = Main::new().unwrap();
    let desk = Desk::find(main).unwrap();
    let (red, green) = (Sheet::new(main, |_| {}), Sheet::new(main, |_| {}));
    block(&red, &desk, 100.0, 100.0, 0xe01010);
    block(&green, &desk, 400.0, 100.0, 0x10e010);
    red.show();
    green.show();
    wait(0.5, |_| {});
    let errors = Arc::new(Mutex::new(Vec::new()));
    let told = errors.clone();
    let options = Options {
        target: Target::Region(rect(desk.frame.origin.x, desk.frame.origin.y, 640.0, 360.0)),
        frame_rate: 30,
        quality: Quality::High,
        resolution: Resolution::Full,
        show_cursor: true,
        microphone: None,
        use_microphone: false,
        use_mac_sound: true,
    };
    let recording = Recording::start(folder, options, &[red.id()], move |e| told.lock().unwrap().push(e)).unwrap();
    wait(2.0, |t| block(&red, &desk, 100.0, 100.0 + (t * 8.0).sin() * 6.0, 0xe01010));
    recording.pause();
    let paused = recording.length();
    wait(1.0, |_| {});
    assert!((recording.length() - paused).abs() < 0.01, "a pause has no length");
    recording.resume();
    wait(2.0, |_| {});
    let length = recording.length();
    recording.stop().unwrap();
    assert!((3.3..5.0).contains(&length), "{length}");
    assert_eq!(*errors.lock().unwrap(), Vec::<String>::new());
    folder.join(session::PICTURE)
}

#[test]
fn a_recording_shows_what_it_should_and_can_be_made_smaller() {
    on_main(|| {
        let folder = tempfile::tempdir().unwrap();
        let raw = folder.path().join("raw");
        let picture = record(&raw);
        let about = media::describe(&picture).unwrap();
        let frames = media::frames(&picture).unwrap();
        let gaps: Vec<_> = frames.windows(2).filter(|f| f[1].0 - f[0].0 > 0.1).map(|f| (f[0], f[1].0)).collect();
        println!("{} frames, the last {:?}, gaps {gaps:.2?}", frames.len(), frames.last());
        assert!(frames.is_sorted_by(|a, b| a.0 < b.0), "the frames are not in their order");
        println!("the raw recording: {about:?}, {} bytes", std::fs::metadata(&picture).unwrap().len());
        assert!((3.0..5.2).contains(&about.seconds), "{about:?}");
        assert!(about.width >= 640 && about.height >= 360);

        // The place of the red window is red. The green one is not there.
        let (r, g, b) = colour_at(&picture, 180.0 / 640.0, 180.0 / 360.0);
        assert!(r > 150 && g < 90 && b < 90, "the kept window is {r} {g} {b}");
        let (r, g, b) = colour_at(&picture, 480.0 / 640.0, 180.0 / 360.0);
        assert!(!(g > 150 && r < 90 && b < 90), "our own window is in the recording: {r} {g} {b}");

        let done = folder.path().join("done.mp4");
        let length_of = |p: &Path| media::describe(p).map(|d| d.seconds);
        let join = |p: Option<&Path>, m: Option<&Path>, out: &Path| media::join(p, m, out);
        session::finish(&raw, plain(), &done, length_of, join).unwrap();
        let whole = media::describe(&done).unwrap();
        println!("the finished recording: {whole:?}");
        assert!((whole.seconds - about.seconds).abs() < 0.4, "{whole:?}");

        // With a voice beside it.
        let (voice, spoken) = (folder.path().join("voice.wav"), folder.path().join("spoken.mp4"));
        tone(&voice, about.seconds);
        media::join(Some(&picture), Some(&voice), &spoken).unwrap();
        assert!(media::describe(&spoken).unwrap().has_sound);
        let bars = media::waveform(&spoken, 40).unwrap();
        assert!(bars.len() == 40 && bars[20] > 0.5, "{bars:?}");

        let choice = Choice { goal: Goal::Balanced, resolution: None, codec: Codec::H264, frames: None, sound: Sound::K128 };
        let plan = Plan::make(&spoken, &choice).unwrap();
        println!("the guess: {:?}", plan.guess);
        let out = plan.run(&spoken, &folder.path().join("draft"), folder.path(), "small", |_| true).unwrap();
        let small = media::describe(&out).unwrap();
        println!("the copy: {small:?}, {} bytes", std::fs::metadata(&out).unwrap().len());
        assert!((small.seconds - about.seconds).abs() < 0.5 && small.has_sound, "{small:?}");
        let (r, g, b) = colour_at(&out, 180.0 / 640.0, 180.0 / 360.0);
        assert!(r > 150 && g < 90 && b < 90, "the copy has other colours: {r} {g} {b}");
        let stopped = plan.run(&spoken, &folder.path().join("draft"), folder.path(), "stopped", |_| false);
        assert_eq!(stopped.unwrap_err(), shrink::STOPPED);
    });
}

/// A window of another app: Boncuk leaves its own out.
struct Other(std::process::Child, String);

impl Other {
    fn open(name: &str, tint: &str, place: (i32, i32, i32, i32), on_top: bool) -> Self {
        let (x, y, w, h) = place;
        let script = format!(
            "Add-Type -AssemblyName System.Windows.Forms; $f = New-Object Windows.Forms.Form; $f.Text = '{name}'; \
             $f.BackColor = '{tint}'; $f.StartPosition = 'Manual'; $f.SetBounds({x}, {y}, {w}, {h}); \
             $f.TopMost = ${on_top}; [void]$f.ShowDialog()"
        );
        Self(std::process::Command::new("powershell").args(["-NoProfile", "-Command", &script]).spawn().unwrap(), name.into())
    }

    fn target(&self, desk: &Desk) -> Target {
        let name: Vec<u16> = self.1.encode_utf16().chain([0]).collect();
        for _ in 0..200 {
            if let Ok(window) = unsafe { FindWindowW(None, PCWSTR(name.as_ptr())) } {
                wait(1.0, |_| {});
                let mut r = RECT::default();
                unsafe { GetWindowRect(window, &mut r) }.unwrap();
                let point = |v: i32| v as f64 / desk.scale;
                let frame = rect(point(r.left), point(r.top), point(r.right - r.left), point(r.bottom - r.top));
                return Target::Window { id: window.0 as usize as u32, frame };
            }
            wait(0.1, |_| {});
        }
        panic!("{} did not open", self.1);
    }
}

impl Drop for Other {
    fn drop(&mut self) {
        let _ = self.0.kill();
    }
}

#[test]
fn a_recorded_window_shows_nothing_that_lies_over_it() {
    on_main(|| {
        let desk = Desk::find(Main::new().unwrap()).unwrap();
        let below = Other::open("Boncuk test below", "Red", (60, 60, 500, 400), false);
        let target = below.target(&desk);
        let above = Other::open("Boncuk test above", "Blue", (160, 160, 300, 200), true);
        above.target(&desk);
        let folder = tempfile::tempdir().unwrap();
        let options = Options {
            target,
            frame_rate: 30,
            quality: Quality::High,
            resolution: Resolution::Full,
            show_cursor: false,
            microphone: None,
            use_microphone: false,
            use_mac_sound: false,
        };
        let recording = Recording::start(folder.path(), options, &[], |e| panic!("{e}")).unwrap();
        wait(2.0, |_| {});
        recording.stop().unwrap();
        let picture = folder.path().join(session::PICTURE);
        println!("a window: {:?}", media::describe(&picture).unwrap());
        let (r, g, b) = colour_at(&picture, 0.5, 0.5);
        assert!(r > 150 && g < 90 && b < 90, "over the window lies {r} {g} {b}");
    });
}

#[test]
fn a_recording_that_was_cut_off_can_still_be_finished() {
    on_main(|| {
        let folder = tempfile::tempdir().unwrap();
        let raw = folder.path().join("raw");
        let picture = record(&raw);
        let whole = std::fs::read(&picture).unwrap();
        // As after a crash: the end of the file is missing.
        std::fs::write(&picture, &whole[..whole.len() * 7 / 10]).unwrap();
        let done = folder.path().join("done.mp4");
        let length_of = |p: &Path| media::describe(p).map(|d| d.seconds);
        let join = |p: Option<&Path>, m: Option<&Path>, out: &Path| media::join(p, m, out);
        session::finish(&raw, plain(), &done, length_of, join).unwrap();
        let about = media::describe(&done).unwrap();
        println!("after a crash: {about:?}");
        assert!(about.seconds > 0.8, "{about:?}");
    });
}

#[test]
fn a_sound_is_written_and_read_again() {
    let folder = tempfile::tempdir().unwrap();
    let wav = folder.path().join("tone.wav");
    tone(&wav, 3.0);
    let m4a = folder.path().join("tone.m4a");
    media::join(None, Some(&wav), &m4a).unwrap();
    let about = media::describe(&m4a).unwrap();
    assert!(about.has_sound && about.width == 0 && (about.seconds - 3.0).abs() < 0.1, "{about:?}");
    let back = folder.path().join("back.wav");
    media::extract_sound(&m4a, &back).unwrap();
    let mut reader = Reader::open(&back).unwrap();
    let loudest = reader.read(48_000, 4800).unwrap().iter().fold(0.0f32, |a, b| a.max(b.abs()));
    assert!((0.3..0.5).contains(&loudest), "{loudest}");

    let plan = shrink::Plan::make(&wav).unwrap();
    let out = plan.run(&wav, Level::Close, folder.path(), "close", |_| {}).unwrap().expect("a WAV gets much smaller");
    assert!((media::describe(&out).unwrap().seconds - 3.0).abs() < 0.1);
}

/// A picture with something in it, so that quality can be seen.
fn picture_of(width: u32, height: u32) -> Image {
    let pixel = |x: u32, y: u32| [(x * 255 / width) as u8, (y * 255 / height) as u8, ((x / 9 + y / 7) % 2 * 120) as u8, 255];
    Image { width, height, bytes: (0..height).flat_map(|y| (0..width).flat_map(move |x| pixel(x, y))).collect() }
}

#[test]
fn pictures_are_read_written_and_made_smaller() {
    let folder = tempfile::tempdir().unwrap();
    let path = folder.path().join("a picture ş.png");
    let image = picture_of(800, 500);
    std::fs::write(&path, picture::encode(&image, Kind::Png).unwrap()).unwrap();
    assert_eq!(picture::size(&path).unwrap(), (800, 500));
    assert!(picture::load(&path, None).unwrap().bytes == image.bytes, "a PNG keeps every pixel");
    let small = picture::decode(&picture::thumbnail(&path, 128).unwrap()).unwrap();
    assert_eq!((small.width, small.height), (128, 80));
    let plan = shrink::Plan::make(&path).unwrap();
    println!("a picture of {} bytes could have {:?}", plan.bytes, plan.sizes);
}

#[test]
fn what_is_copied_is_read_again() {
    let folder = tempfile::tempdir().unwrap();
    let file = folder.path().join("a name with ş and %20.txt");
    std::fs::write(&file, "x").unwrap();
    let png = picture::encode(&picture_of(32, 20), Kind::Png).unwrap();
    let before = clipboard::count();
    for copied in [Copied::Text("Günaydın \n 早安".into()), Copied::Files(vec![file])] {
        assert!(clipboard::write(&copied));
        assert_eq!(clipboard::read(), Some(copied));
    }
    assert!(clipboard::write(&Copied::Picture { png, width: 32, height: 20 }));
    let Some(Copied::Picture { png, width: 32, height: 20 }) = clipboard::read() else { panic!("no picture") };
    assert!(picture::decode(&png).unwrap().bytes == picture_of(32, 20).bytes);
    assert!(clipboard::count() > before);
}

#[test]
fn files_are_marked_and_thrown_away() {
    let folder = tempfile::tempdir().unwrap();
    let (file, other) = (folder.path().join("one.mp4"), folder.path().join("two.mp4"));
    std::fs::write(&file, "x").unwrap();
    assert!(!system::is_marked(&file));
    system::mark(&file).unwrap();
    assert!(system::is_marked(&file));
    std::fs::rename(&file, &other).unwrap();
    assert!(system::is_marked(&other), "the mark stays with a new name");
    assert_eq!(std::fs::read(&other).unwrap(), b"x");
    system::move_to_trash(&other).unwrap();
    assert!(!other.exists());
    assert!(system::free_space(folder.path()).unwrap() > 1 << 20);
}

#[test]
fn the_system_answers() {
    on_main(|| {
        println!("{} {:?} h265 {}", system::language(), system::local_time(), boncuk_win::render::has_h265());
        assert!(system::local_time()[0] > 2025);
        assert!(!system::language().is_empty());
        assert!(!system::opens_media());
        let main = Main::new().unwrap();
        for desk in Desk::all(main) {
            println!("{desk:?}");
            let (x, y) = desk.pixel(desk.frame.origin.x + 10.0, desk.frame.origin.y + 20.0);
            let back = desk.point(x, y);
            assert!((back.x - desk.frame.origin.x - 10.0).abs() < 1.0 && (back.y - desk.frame.origin.y - 20.0).abs() < 1.0);
        }
    });
}
