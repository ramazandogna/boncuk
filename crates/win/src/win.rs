//! Small things that every module needs to talk to Windows.

use std::cell::Cell;
use std::os::windows::ffi::OsStrExt;
use std::path::Path;

use windows::Win32::Foundation::RPC_E_CHANGED_MODE;
use windows::Win32::Media::MediaFoundation::{MF_VERSION, MFSTARTUP_FULL, MFStartup};
use windows::Win32::System::Com::{COINIT_MULTITHREADED, CoInitializeEx};
use windows::Win32::System::Performance::{QueryPerformanceCounter, QueryPerformanceFrequency};
use windows::core::Error;

/// An object that Windows lets us use from any thread, although its type does not say so.
pub struct Shared<T>(pub T);
// SAFETY: only used for objects of Media Foundation, Direct3D and Windows.Graphics.Capture,
// which are free-threaded, and Direct3D is told to protect its context.
unsafe impl<T> Send for Shared<T> {}
unsafe impl<T> Sync for Shared<T> {}

pub fn text(error: Error) -> String {
    format!("{} ({:#010x})", error.message(), error.code().0)
}

/// Text as Windows wants it, with the zero at the end.
pub fn wide(text: &str) -> Vec<u16> {
    text.encode_utf16().chain([0]).collect()
}

pub fn wide_path(path: &Path) -> Vec<u16> {
    path.as_os_str().encode_wide().chain([0]).collect()
}

/// Makes this thread ready for Media Foundation and the other parts that need COM. The
/// main thread already has its own kind, which works too.
pub fn ready() -> crate::Result<()> {
    thread_local!(static DONE: Cell<bool> = const { Cell::new(false) });
    static MEDIA: std::sync::OnceLock<Result<(), String>> = std::sync::OnceLock::new();
    if !DONE.replace(true) {
        let made = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) };
        if made.is_err() && made != RPC_E_CHANGED_MODE {
            DONE.set(false);
            return Err(text(made.into()));
        }
    }
    // Editions of Windows without the media features answer here.
    MEDIA.get_or_init(|| unsafe { MFStartup(MF_VERSION, MFSTARTUP_FULL) }.map_err(text)).clone()
}

/// Seconds on the clock that the pictures and the sounds are stamped with.
pub fn now() -> f64 {
    let (mut count, mut rate) = (0i64, 0i64);
    // SAFETY: both only fill a number, and cannot fail since Windows XP.
    unsafe {
        let _ = QueryPerformanceCounter(&mut count);
        let _ = QueryPerformanceFrequency(&mut rate);
    }
    count as f64 / rate.max(1) as f64
}
