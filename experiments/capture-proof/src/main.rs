//! Roadmap step 1. Three questions, one small app:
//!
//! 1. Does the capture filter hide our panel and keep our camera window?
//! 2. Do the microphone and the Mac's sound land on separate tracks?
//! 3. Does the file open after the app is killed while recording?
//!
//! `capture-proof permissions` asks macOS for access and reports the answers.
//! `capture-proof record <file.mov> <seconds> [--unfiltered] [--camera]` records.

mod recorder;
mod windows;

use std::path::PathBuf;
use std::sync::mpsc;
use std::time::Duration;

use block2::RcBlock;
use objc2::MainThreadMarker;
use objc2::runtime::Bool;
use objc2_app_kit::{NSApplication, NSApplicationActivationPolicy};
use objc2_av_foundation::{AVCaptureDevice, AVMediaType, AVMediaTypeAudio, AVMediaTypeVideo};
use objc2_core_graphics::{CGPreflightScreenCaptureAccess, CGRequestScreenCaptureAccess};

type Result<T> = std::result::Result<T, String>;

struct Options {
    file: PathBuf,
    seconds: u64,
    unfiltered: bool,
    camera: bool,
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let mtm = MainThreadMarker::new().expect("main runs on the main thread");
    let app = NSApplication::sharedApplication(mtm);
    app.setActivationPolicy(NSApplicationActivationPolicy::Accessory);

    let job: Box<dyn FnOnce() -> Result<()> + Send> = match args.first().map(String::as_str) {
        Some("permissions") => Box::new(|| {
            ask_permissions();
            Ok(())
        }),
        Some("record") if args.len() >= 3 => {
            let options = Options {
                file: PathBuf::from(&args[1]),
                seconds: args[2].parse().expect("seconds must be a number"),
                unfiltered: args.iter().any(|a| a == "--unfiltered"),
                camera: args.iter().any(|a| a == "--camera"),
            };
            let ids = windows::open_first(mtm, options.camera);
            Box::new(move || recorder::record(&options, ids))
        }
        _ => {
            eprintln!("usage: capture-proof permissions | record <file.mov> <seconds> [--unfiltered] [--camera]");
            std::process::exit(2);
        }
    };

    // AppKit owns the main thread; the test itself waits on another one.
    std::thread::spawn(move || {
        let code = match job() {
            Ok(()) => 0,
            Err(e) => {
                eprintln!("FAILED: {e}");
                1
            }
        };
        std::process::exit(code);
    });
    app.run();
}

fn ask_permissions() {
    let screen = CGPreflightScreenCaptureAccess() || CGRequestScreenCaptureAccess();
    println!("screen: {screen}");
    let (audio, video) = unsafe { (AVMediaTypeAudio.unwrap(), AVMediaTypeVideo.unwrap()) };
    println!("microphone: {}", ask_media(audio));
    println!("camera: {}", ask_media(video));
}

fn ask_media(kind: &AVMediaType) -> bool {
    let (tx, rx) = mpsc::channel();
    let done = RcBlock::new(move |granted: Bool| {
        let _ = tx.send(granted.as_bool());
    });
    unsafe { AVCaptureDevice::requestAccessForMediaType_completionHandler(kind, &done) };
    rx.recv_timeout(Duration::from_secs(120)).unwrap_or(false)
}
