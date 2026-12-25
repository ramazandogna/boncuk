//! Words from sound, on the device. The recording never leaves the Mac.

use std::ffi::{CStr, CString, c_char, c_void};
use std::path::Path;
use std::sync::mpsc::{Sender, channel};

use serde::{Deserialize, Serialize};

use crate::{Result, media};

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Line {
    pub start: f64,
    pub end: f64,
    pub text: String,
}

type Done = unsafe extern "C" fn(*mut c_void, bool, *const c_char);

unsafe extern "C" {
    fn boncuk_captions(path: *const c_char, locale: *const c_char, context: *mut c_void, done: Done);
    fn boncuk_captions_available() -> bool;
}

pub fn available() -> bool {
    unsafe { boncuk_captions_available() }
}

/// Blocks until the whole file is written down. `locale` is like `tr_TR`.
pub fn make(path: &Path, locale: &str) -> Result<Vec<Line>> {
    let sound = std::env::temp_dir().join(format!("boncuk-captions-{}.wav", std::process::id()));
    let _ = std::fs::remove_file(&sound);
    media::extract_sound(path, &sound)?;
    let answer = ask(&sound, locale);
    let _ = std::fs::remove_file(&sound);
    serde_json::from_str(&answer?).map_err(|e| e.to_string())
}

fn ask(sound: &Path, locale: &str) -> Result<String> {
    unsafe extern "C" fn done(context: *mut c_void, good: bool, text: *const c_char) {
        let sender = unsafe { Box::from_raw(context.cast::<Sender<Result<String>>>()) };
        let text = unsafe { CStr::from_ptr(text) }.to_string_lossy().into_owned();
        let _ = sender.send(if good { Ok(text) } else { Err(text) });
    }
    let path = CString::new(sound.to_string_lossy().as_bytes()).map_err(|e| e.to_string())?;
    let locale = CString::new(locale).map_err(|e| e.to_string())?;
    let (sender, receiver) = channel::<Result<String>>();
    let context = Box::into_raw(Box::new(sender)).cast::<c_void>();
    // `done` runs exactly once and takes the sender back.
    unsafe { boncuk_captions(path.as_ptr(), locale.as_ptr(), context, done) };
    receiver.recv().map_err(|_| "captions stopped")?
}
