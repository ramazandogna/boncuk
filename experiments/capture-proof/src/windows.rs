//! Four plain windows in colours that are easy to find in a frame.
//!
//! Must never be recorded: panel (magenta), late panel (cyan, opened mid-recording).
//! Must be recorded: camera (green), picture (yellow, opened mid-recording).

use std::sync::mpsc;

use dispatch2::DispatchQueue;
use objc2::rc::Retained;
use objc2::{MainThreadMarker, MainThreadOnly};
use objc2_app_kit::{
    NSBackingStoreType, NSColor, NSPanel, NSScreen, NSStatusWindowLevel, NSWindowStyleMask,
};
use objc2_av_foundation::{
    AVCaptureDevice, AVCaptureDeviceInput, AVCaptureSession, AVCaptureVideoPreviewLayer,
    AVLayerVideoGravityResizeAspectFill, AVMediaTypeVideo,
};
use objc2_foundation::{NSPoint, NSRect, NSSize};

pub type WindowId = u32;

pub struct FirstWindows {
    pub camera: WindowId,
}

pub struct LateWindows {
    pub picture: WindowId,
}

pub fn open_first(mtm: MainThreadMarker, real_camera: bool) -> FirstWindows {
    let screen = NSScreen::mainScreen(mtm).expect("a display").frame();
    let top = screen.origin.y + screen.size.height;
    open(mtm, (1.0, 0.0, 1.0), screen.origin.x + screen.size.width / 2.0 - 172.0, top - 380.0, 344.0, 330.0);
    let camera = open(mtm, (0.0, 1.0, 0.0), screen.origin.x + screen.size.width - 360.0, screen.origin.y + 120.0, 300.0, 300.0);
    if real_camera {
        show_camera(&camera);
    }
    FirstWindows { camera: camera.windowNumber() as WindowId }
}

/// Opens the windows that appear while recording. Call from any thread but main.
pub fn open_late() -> LateWindows {
    let (tx, rx) = mpsc::channel();
    DispatchQueue::main().exec_async(move || {
        let mtm = MainThreadMarker::new().expect("main queue");
        let screen = NSScreen::mainScreen(mtm).expect("a display").frame();
        open(mtm, (0.0, 1.0, 1.0), screen.origin.x + 60.0, screen.origin.y + 480.0, 300.0, 200.0);
        let picture = open(mtm, (1.0, 1.0, 0.0), screen.origin.x + 60.0, screen.origin.y + 120.0, 300.0, 200.0);
        let _ = tx.send(LateWindows { picture: picture.windowNumber() as WindowId });
    });
    rx.recv().expect("late windows")
}

fn open(mtm: MainThreadMarker, rgb: (f64, f64, f64), x: f64, y: f64, w: f64, h: f64) -> Retained<NSPanel> {
    let panel = NSPanel::initWithContentRect_styleMask_backing_defer(
        NSPanel::alloc(mtm),
        NSRect::new(NSPoint::new(x, y), NSSize::new(w, h)),
        NSWindowStyleMask::Borderless | NSWindowStyleMask::NonactivatingPanel,
        NSBackingStoreType::Buffered,
        false,
    );
    unsafe { panel.setReleasedWhenClosed(false) };
    panel.setHidesOnDeactivate(false);
    panel.setLevel(NSStatusWindowLevel);
    panel.setBackgroundColor(Some(&NSColor::colorWithSRGBRed_green_blue_alpha(rgb.0, rgb.1, rgb.2, 1.0)));
    panel.orderFrontRegardless();
    // The windows live until the process ends.
    std::mem::forget(panel.clone());
    panel
}

/// Puts the live camera in the middle, leaving a green frame around it.
fn show_camera(panel: &NSPanel) {
    unsafe {
        let device = AVCaptureDevice::defaultDeviceWithMediaType(AVMediaTypeVideo.unwrap()).expect("a camera");
        let input = AVCaptureDeviceInput::deviceInputWithDevice_error(&device).expect("camera input");
        let session = AVCaptureSession::new();
        session.addInput(&input);
        let layer = AVCaptureVideoPreviewLayer::layerWithSession(&session);
        layer.setVideoGravity(AVLayerVideoGravityResizeAspectFill.unwrap());
        layer.setFrame(NSRect::new(NSPoint::new(40.0, 40.0), NSSize::new(220.0, 220.0)));
        let view = panel.contentView().expect("content view");
        view.setWantsLayer(true);
        view.layer().expect("layer").addSublayer(&layer);
        session.startRunning();
        std::mem::forget(session);
    }
}
