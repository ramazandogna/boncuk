//! Clipboard, Trash, permissions and the other small things macOS does for us.

use std::cell::RefCell;
use std::collections::HashMap;
use std::ffi::CString;
use std::os::unix::ffi::OsStrExt;
use std::path::Path;
use std::sync::mpsc;
use std::time::Duration;

use block2::RcBlock;
use objc2::rc::Retained;
use objc2::runtime::{Bool, ProtocolObject};
use objc2::{AllocAnyThread, MainThreadMarker};
use objc2_app_kit::{
    NSHapticFeedbackManager, NSHapticFeedbackPattern, NSHapticFeedbackPerformanceTime, NSHapticFeedbackPerformer, NSPasteboard,
    NSPasteboardWriting, NSSound, NSWorkspace,
};
use objc2_av_foundation::{AVAuthorizationStatus, AVCaptureDevice, AVMediaType};
use objc2_core_graphics::{CGPreflightScreenCaptureAccess, CGRequestScreenCaptureAccess};
use objc2_foundation::{NSArray, NSBundle, NSData, NSFileManager, NSString, NSURL};
use objc2_service_management::{SMAppService, SMAppServiceStatus};
use objc2_uniform_type_identifiers::UTType;
use serde::{Deserialize, Serialize};

use crate::Result;
use crate::ffi::{text, url};
use crate::notes;
pub use crate::notes::{answer_notes, notify};

/// Puts the file itself on the clipboard, ready to paste into Finder, a mail or a chat.
pub fn copy_file(path: &Path) -> bool {
    let board = NSPasteboard::generalPasteboard();
    board.clearContents();
    let item: Retained<ProtocolObject<dyn NSPasteboardWriting>> = ProtocolObject::from_retained(url(path));
    board.writeObjects(&NSArray::from_retained_slice(&[item]))
}

pub fn move_to_trash(path: &Path) -> Result<()> {
    NSFileManager::defaultManager().trashItemAtURL_resultingItemURL_error(&url(path), None).map_err(|e| text(&e))
}

pub fn show_in_finder(path: &Path) {
    NSWorkspace::sharedWorkspace().activateFileViewerSelectingURLs(&NSArray::from_retained_slice(&[url(path)]));
}

pub fn open_link(link: &str) {
    if let Some(url) = NSURL::URLWithString(&NSString::from_str(link)) {
        NSWorkspace::sharedWorkspace().openURL(&url);
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Permission {
    Screen,
    Microphone,
    Camera,
    Notifications,
    /// Pressing ⌘V in the app in front.
    Paste,
}

/// What macOS thinks of a permission.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum Grant {
    Granted,
    Unasked,
    /// macOS does not ask again. Only the person can change it, in System Settings.
    Denied,
}

impl Permission {
    /// Never asks. For the screen macOS does not say whether it has asked before.
    pub fn state(self) -> Grant {
        if self.granted() {
            return Grant::Granted;
        }
        if self == Self::Notifications {
            return notes::state();
        }
        if self == Self::Paste {
            return Grant::Unasked;
        }
        let status = |p: Self| unsafe { AVCaptureDevice::authorizationStatusForMediaType(p.media()) };
        if self == Self::Screen || status(self) == AVAuthorizationStatus::NotDetermined { Grant::Unasked } else { Grant::Denied }
    }

    fn media(self) -> &'static AVMediaType {
        if self == Self::Camera { crate::media::video() } else { crate::media::sound() }
    }

    pub fn granted(self) -> bool {
        match self {
            Self::Screen => CGPreflightScreenCaptureAccess(),
            Self::Notifications => notes::state() == Grant::Granted,
            Self::Paste => crate::paste::allowed(),
            _ => unsafe { AVCaptureDevice::authorizationStatusForMediaType(self.media()) == AVAuthorizationStatus::Authorized },
        }
    }

    /// Lets macOS ask, and waits for the answer. Not on the main thread. For the
    /// screen macOS only opens its question; the person turns it on in Settings.
    pub fn ask(self) -> bool {
        if self.granted() {
            return true;
        }
        if self == Self::Screen {
            return CGRequestScreenCaptureAccess();
        }
        if self == Self::Notifications {
            return notes::ask();
        }
        if self == Self::Paste {
            return crate::paste::ask();
        }
        let (tx, rx) = mpsc::channel();
        let done = RcBlock::new(move |granted: Bool| {
            let _ = tx.send(granted.as_bool());
        });
        unsafe { AVCaptureDevice::requestAccessForMediaType_completionHandler(self.media(), &done) };
        rx.recv_timeout(Duration::from_secs(300)).unwrap_or(false)
    }

    pub fn open_settings(self) {
        if self == Self::Notifications {
            return open_link("x-apple.systempreferences:com.apple.Notifications-Settings.extension");
        }
        let page = match self {
            Self::Screen => "ScreenCapture",
            Self::Microphone => "Microphone",
            Self::Camera => "Camera",
            Self::Paste => "Accessibility",
            Self::Notifications => return,
        };
        open_link(&format!("x-apple.systempreferences:com.apple.preference.security?Privacy_{page}"));
    }
}

/// Where the person can give the Documents folder back to us.
pub fn open_folder_settings() {
    open_link("x-apple.systempreferences:com.apple.preference.security?Privacy_FilesAndFolders");
}

/// Bytes that can still be written where `path` is.
pub fn free_space(path: &Path) -> Option<u64> {
    let path = CString::new(path.as_os_str().as_bytes()).ok()?;
    let mut about = std::mem::MaybeUninit::<libc::statfs>::uninit();
    // SAFETY: statfs fills the whole struct when it returns 0.
    let about = unsafe {
        if libc::statfs(path.as_ptr(), about.as_mut_ptr()) != 0 {
            return None;
        }
        about.assume_init()
    };
    Some(about.f_bavail * about.f_bsize as u64)
}

const MARK: &std::ffi::CStr = c"com.ramazandogna.boncuk";

/// Marks a file as made by Boncuk. The mark stays when the file is renamed, and
/// only marked files are ever thrown away when their time is up.
pub fn mark(path: &Path) -> Result<()> {
    let file = CString::new(path.as_os_str().as_bytes()).map_err(|e| e.to_string())?;
    let done = unsafe { libc::setxattr(file.as_ptr(), MARK.as_ptr(), b"1".as_ptr().cast(), 1, 0, 0) };
    if done == 0 { Ok(()) } else { Err(std::io::Error::last_os_error().to_string()) }
}

pub fn is_marked(path: &Path) -> bool {
    let Ok(file) = CString::new(path.as_os_str().as_bytes()) else { return false };
    unsafe { libc::getxattr(file.as_ptr(), MARK.as_ptr(), std::ptr::null_mut(), 0, 0, 0) >= 0 }
}

/// Starts or stops opening Boncuk when the Mac starts.
pub fn open_at_login(on: bool) -> Result<()> {
    unsafe {
        let service = SMAppService::mainAppService();
        let is_on = service.status() == SMAppServiceStatus::Enabled;
        match (on, is_on) {
            (true, false) => service.registerAndReturnError().map_err(|e| text(&e)),
            (false, true) => service.unregisterAndReturnError().map_err(|e| text(&e)),
            _ => Ok(()),
        }
    }
}

/// What Boncuk offers to open by itself: every sound and video its player can play.
const MEDIA: [&str; 6] = [
    "public.mpeg-4",
    "com.apple.quicktime-movie",
    "com.apple.m4v-video",
    "com.apple.m4a-audio",
    "public.mp3",
    "com.microsoft.waveform-audio",
];

/// Every picture that its viewer can show.
const PICTURES: [&str; 7] = [
    "public.png",
    "public.jpeg",
    "public.heic",
    "com.compuserve.gif",
    "public.tiff",
    "org.webmproject.webp",
    "com.microsoft.bmp",
];

fn types(pictures: bool) -> impl Iterator<Item = Retained<UTType>> {
    let names: &[&str] = if pictures { &PICTURES } else { &MEDIA };
    names.iter().filter_map(|name| UTType::typeWithIdentifier(&NSString::from_str(name)))
}

/// Whether all of them open in this app.
pub fn opens_here(pictures: bool) -> bool {
    let us = NSBundle::mainBundle().bundleURL().path();
    let space = NSWorkspace::sharedWorkspace();
    us.is_some() && types(pictures).all(|kind| space.URLForApplicationToOpenContentType(&kind).and_then(|app| app.path()) == us)
}

/// Makes this app the one that opens them. macOS may ask the person, so this waits.
pub fn open_here(pictures: bool) -> Result<()> {
    let us = NSBundle::mainBundle().bundleURL();
    let space = NSWorkspace::sharedWorkspace();
    for kind in types(pictures) {
        crate::ffi::wait_up_to(300, |done| {
            space.setDefaultApplicationAtURL_toOpenContentType_completionHandler(&us, &kind, Some(done))
        })?;
    }
    Ok(())
}

/// A light tap on the trackpad.
pub fn tap() {
    let performer = NSHapticFeedbackManager::defaultPerformer();
    performer.performFeedbackPattern_performanceTime(NSHapticFeedbackPattern::Alignment, NSHapticFeedbackPerformanceTime::Now);
}

thread_local! {
    static SOUNDS: RefCell<HashMap<&'static str, Retained<NSSound>>> = RefCell::default();
}

/// Plays a short interface sound and returns its length.
pub fn play(_: MainThreadMarker, name: &'static str, data: &'static [u8], volume: f32) -> Duration {
    SOUNDS.with_borrow_mut(|sounds| {
        let sound = sounds
            .entry(name)
            .or_insert_with(|| NSSound::initWithData(NSSound::alloc(), &NSData::with_bytes(data)).expect("our own sound"));
        sound.stop();
        sound.setVolume(volume);
        sound.play();
        Duration::from_secs_f64(sound.duration())
    })
}

/// The first language of the Mac, like `tr-TR`.
pub fn language() -> String {
    objc2_foundation::NSLocale::preferredLanguages().firstObject().map_or("en".into(), |l| l.to_string())
}

/// The two letters of the country that this Mac is in, as far as its time zone tells. The
/// region of the settings comes second: many people leave the one of another country.
pub fn country() -> String {
    let zone = objc2_foundation::NSTimeZone::localTimeZone().name().to_string();
    let list = std::fs::read_to_string("/usr/share/zoneinfo/zone.tab").unwrap_or_default();
    country_in(&list, &zone)
        .or_else(|| objc2_foundation::NSLocale::currentLocale().regionCode().map(|c| c.to_string()))
        .unwrap_or_default()
}

/// Each line has the country, a place on the map and the zone, with tabs in between.
fn country_in(list: &str, zone: &str) -> Option<String> {
    list.lines()
        .filter(|line| !line.starts_with('#'))
        .map(|line| line.split('\t').collect::<Vec<_>>())
        .find(|parts| parts.get(2) == Some(&zone))
        .map(|parts| parts[0].to_string())
}

/// Reads a small public file. Sends nothing about the person or the Mac.
pub fn fetch(link: &str) -> Option<Vec<u8>> {
    let url = NSURL::URLWithString(&NSString::from_str(link))?;
    NSData::dataWithContentsOfURL(&url).map(|d| d.to_vec())
}

/// Year, month, day, hour and minute on the wall clock.
pub fn local_time() -> [i32; 5] {
    unsafe {
        let now = libc::time(std::ptr::null_mut());
        let mut at = std::mem::zeroed::<libc::tm>();
        libc::localtime_r(&now, &mut at);
        [at.tm_year + 1900, at.tm_mon + 1, at.tm_mday, at.tm_hour, at.tm_min]
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_time_zone_knows_the_country() {
        let list = std::fs::read_to_string("/usr/share/zoneinfo/zone.tab").unwrap();
        for (zone, country) in [("Asia/Tokyo", Some("JP")), ("Europe/Istanbul", Some("TR")), ("UTC", None)] {
            assert_eq!(country_in(&list, zone).as_deref(), country);
        }
    }
}
