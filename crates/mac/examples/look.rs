//! look <file.png> [x y width height]: a picture of Boncuk's own windows on the
//! wallpaper. No other app is in it. The part is in points of the main display.

use std::path::Path;
use std::sync::mpsc;

use block2::RcBlock;
use objc2::{AnyThread, MainThreadMarker};
use objc2_app_kit::{NSApplication, NSBitmapImageFileType, NSBitmapImageRep};
use objc2_core_foundation::{CGPoint, CGRect, CGSize};
use objc2_core_graphics::{CGImage, CGMainDisplayID};
use objc2_foundation::{NSArray, NSDictionary, NSError};
use objc2_screen_capture_kit::{SCContentFilter, SCScreenshotManager, SCShareableContent, SCStreamConfiguration};

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let numbers: Vec<f64> = args[1..].iter().filter_map(|a| a.parse().ok()).collect();
    let _app = NSApplication::sharedApplication(MainThreadMarker::new().unwrap());
    let (tx, rx) = mpsc::channel();
    let file = args[0].clone();
    // SAFETY: plain ScreenCaptureKit calls with values that live long enough.
    unsafe {
        let block = RcBlock::new(move |content: *mut SCShareableContent, _: *mut NSError| {
            let content = content.as_ref().expect("the screen permission is needed");
            let display = content.displays().iter().find(|d| d.displayID() == CGMainDisplayID()).unwrap();
            let me = std::process::id() as i32;
            let windows: Vec<_> = content
                .windows()
                .iter()
                .filter(|w| {
                    let Some(owner) = w.owningApplication() else { return false };
                    let (id, boncuk) = (owner.bundleIdentifier().to_string(), "com.ramazandogna.boncuk");
                    (id.starts_with(boncuk) && owner.processID() != me) || (w.windowLayer() < -1000 && !id.contains("finder"))
                })
                .collect();
            let filter = SCContentFilter::initWithDisplay_includingWindows(
                SCContentFilter::alloc(),
                &display,
                &NSArray::from_retained_slice(&windows),
            );
            let config = SCStreamConfiguration::new();
            let all = display.frame().size;
            let part = match numbers[..] {
                [x, y, w, h] => CGRect::new(CGPoint::new(x, y), CGSize::new(w, h)),
                _ => CGRect::new(CGPoint::new(0.0, 0.0), all),
            };
            config.setSourceRect(part);
            config.setWidth((part.size.width * 2.0) as usize);
            config.setHeight((part.size.height * 2.0) as usize);
            config.setShowsCursor(false);
            let (tx, file) = (tx.clone(), file.clone());
            let done = RcBlock::new(move |image: *mut CGImage, error: *mut NSError| {
                let Some(image) = image.as_ref() else {
                    println!("{:?}", error.as_ref());
                    let _ = tx.send(());
                    return;
                };
                let rep = NSBitmapImageRep::initWithCGImage(NSBitmapImageRep::alloc(), image);
                let data = rep.representationUsingType_properties(NSBitmapImageFileType::PNG, &NSDictionary::new()).unwrap();
                std::fs::write(Path::new(&file), data.to_vec()).unwrap();
                let _ = tx.send(());
            });
            SCScreenshotManager::captureImageWithFilter_configuration_completionHandler(&filter, &config, Some(&done));
        });
        SCShareableContent::getShareableContentExcludingDesktopWindows_onScreenWindowsOnly_completionHandler(false, true, &block);
    }
    let _ = rx.recv_timeout(std::time::Duration::from_secs(10));
}
