//! Tries the capture layer on a real screen. Run it with `examples/run.sh`.
//!
//! `record <folder> [--crash] [--fps N]`: 3 s, 2 s of pause, 3 s with the Mac's sound on.
//! `finish <folder> <out.mp4>`: what Boncuk does after a recording, or after a crash.

use std::path::Path;
use std::time::{Duration, Instant};

use boncuk_core::audio::Polish;
use boncuk_core::session;
use boncuk_core::settings::{Loudness, Noise, Quality};
use boncuk_mac::capture::{Options, Recording, Target};
use boncuk_mac::media;
use objc2::{MainThreadMarker, MainThreadOnly};
use objc2_app_kit::{NSApplication, NSApplicationActivationPolicy, NSBackingStoreType, NSPanel, NSWindowStyleMask};
use objc2_foundation::{NSPoint, NSRect, NSSize};

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let mtm = MainThreadMarker::new().unwrap();
    let app = NSApplication::sharedApplication(mtm);
    app.setActivationPolicy(NSApplicationActivationPolicy::Accessory);
    // An app without any window is not listed, and could not be left out.
    let panel = NSPanel::initWithContentRect_styleMask_backing_defer(
        NSPanel::alloc(mtm),
        NSRect::new(NSPoint::new(20.0, 20.0), NSSize::new(40.0, 40.0)),
        NSWindowStyleMask::NonactivatingPanel,
        NSBackingStoreType::Buffered,
        false,
    );
    panel.orderFrontRegardless();
    std::thread::spawn(move || {
        let result = match args[0].as_str() {
            "record" => record(&args),
            _ => finish(Path::new(&args[1]), Path::new(&args[2])),
        };
        eprintln!("done: {result:?}");
        std::process::exit(result.is_err() as i32);
    });
    app.run();
}

fn record(args: &[String]) -> Result<(), String> {
    let folder = Path::new(&args[1]);
    let fps = args.iter().position(|a| a == "--fps").map_or(60, |i| args[i + 1].parse().unwrap());
    let options = Options {
        target: Target::Display(objc2_core_graphics::CGMainDisplayID()),
        frame_rate: fps,
        quality: Quality::High,
        resolution: Default::default(),
        show_cursor: true,
        microphone: None,
        use_microphone: true,
        use_mac_sound: false,
    };
    std::thread::sleep(Duration::from_millis(300));
    let mut recording = Recording::start(folder, options, &[], |e| eprintln!("ERROR {e}"))?;
    let pause = |s| std::thread::sleep(Duration::from_secs(s));
    pause(3);
    recording.pause();
    let at_pause = recording.length();
    pause(2);
    eprintln!("length at pause {at_pause:.2}, after it {:.2}", recording.length());
    recording.resume();
    recording.set_mac_sound(true);
    pause(1);
    recording.set_microphone(false)?;
    pause(1);
    recording.set_microphone(true)?;
    pause(1);
    if args.iter().any(|a| a == "--crash") {
        eprintln!("crash at {:.2}", recording.length());
        std::process::abort();
    }
    eprintln!("stopping at {:.2}", recording.length());
    recording.stop()
}

fn finish(folder: &Path, out: &Path) -> Result<(), String> {
    let start = Instant::now();
    let polish = Polish { noise: Noise::Medium, loudness: Loudness::Youtube, soften_plosives: true };
    session::finish(folder, polish, out, |path| media::describe(path).map(|d| d.seconds), media::join, &|_| true)?;
    eprintln!("{:?} in {:.2} s", media::describe(out)?, start.elapsed().as_secs_f64());
    Ok(())
}
