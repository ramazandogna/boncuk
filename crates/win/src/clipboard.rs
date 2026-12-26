//! Reads and writes the clipboard of Windows.

use std::path::PathBuf;
use std::time::Duration;

use boncuk_core::clips::Copied;
use windows::Win32::Foundation::{GlobalFree, HANDLE, HGLOBAL, HWND, POINT};
use windows::Win32::System::DataExchange::*;
use windows::Win32::System::Memory::*;
use windows::Win32::System::Ole::{CF_DIB, CF_DIBV5, CF_HDROP, CF_UNICODETEXT};
use windows::Win32::UI::Shell::{DROPFILES, HDROP};
use windows::core::w;

use crate::picture::{self, Kind};
use crate::view::dropped;
use crate::win::{wide, wide_path};

/// Password managers mark what nobody should keep. The last one says it with a zero.
const PRIVATE: [windows::core::PCWSTR; 2] =
    [w!("ExcludeClipboardContentFromMonitorProcessing"), w!("Clipboard Viewer Ignore")];
const HISTORY: windows::core::PCWSTR = w!("CanIncludeInClipboardHistory");
/// A larger picture is not worth its place in a history.
const LARGEST: usize = 64 << 20;

/// Grows whenever something is copied.
pub fn count() -> isize {
    unsafe { GetClipboardSequenceNumber() as isize }
}

/// Windows never asks.
pub fn is_denied() -> bool {
    false
}

/// Only one app can have the clipboard at a time. It is closed when this goes.
struct Open;

impl Open {
    fn new(owner: Option<HWND>) -> Option<Self> {
        for _ in 0..20 {
            if unsafe { OpenClipboard(owner) }.is_ok() {
                return Some(Self);
            }
            std::thread::sleep(Duration::from_millis(10));
        }
        None
    }

    fn get(&self, format: u32) -> Option<Vec<u8>> {
        unsafe {
            let held = HGLOBAL(GetClipboardData(format).ok()?.0);
            let size = GlobalSize(held);
            let from = GlobalLock(held) as *const u8;
            if from.is_null() || size > LARGEST * 4 {
                return None;
            }
            let bytes = std::slice::from_raw_parts(from, size).to_vec();
            let _ = GlobalUnlock(held);
            Some(bytes)
        }
    }

    fn put(&self, format: u32, bytes: &[u8]) -> bool {
        let Some(held) = global(bytes) else { return false };
        unsafe {
            // Windows owns it after this.
            let done = SetClipboardData(format, Some(HANDLE(held.0))).is_ok();
            if !done {
                let _ = GlobalFree(Some(held));
            }
            done
        }
    }
}

impl Drop for Open {
    fn drop(&mut self) {
        let _ = unsafe { CloseClipboard() };
    }
}

/// Bytes in the kind of memory that apps give to each other.
pub(crate) fn global(bytes: &[u8]) -> Option<HGLOBAL> {
    unsafe {
        let held = GlobalAlloc(GMEM_MOVEABLE, bytes.len().max(1)).ok()?;
        let to = GlobalLock(held) as *mut u8;
        if to.is_null() {
            let _ = GlobalFree(Some(held));
            return None;
        }
        std::ptr::copy_nonoverlapping(bytes.as_ptr(), to, bytes.len());
        let _ = GlobalUnlock(held);
        Some(held)
    }
}

pub(crate) fn text_bytes(text: &str) -> Vec<u8> {
    // Windows apps expect both signs at the end of a line.
    let text = text.replace("\r\n", "\n").replace('\n', "\r\n");
    wide(&text).into_iter().flat_map(u16::to_le_bytes).collect()
}

fn has(format: u32) -> bool {
    unsafe { IsClipboardFormatAvailable(format) }.is_ok()
}

/// `None` for what is private, empty or of a kind that is not kept.
pub fn read() -> Option<Copied> {
    let png = unsafe { RegisterClipboardFormatW(w!("PNG")) };
    let open = Open::new(None)?;
    if PRIVATE.iter().any(|name| has(unsafe { RegisterClipboardFormatW(*name) })) {
        return None;
    }
    let history = unsafe { RegisterClipboardFormatW(HISTORY) };
    if has(history) && open.get(history).is_some_and(|b| b.iter().take(4).all(|b| *b == 0)) {
        return None;
    }
    if has(CF_HDROP.0 as u32) {
        let held = unsafe { GetClipboardData(CF_HDROP.0 as u32) }.ok()?;
        let files = dropped(HDROP(held.0));
        if !files.is_empty() {
            return Some(Copied::Files(files));
        }
    }
    // Office apps add a picture of the text that was copied. The text is what was meant.
    if has(CF_UNICODETEXT.0 as u32) {
        let bytes = open.get(CF_UNICODETEXT.0 as u32)?;
        let units: Vec<u16> =
            bytes.chunks_exact(2).map(|b| u16::from_le_bytes([b[0], b[1]])).take_while(|u| *u != 0).collect();
        if !units.is_empty() {
            return Some(Copied::Text(String::from_utf16_lossy(&units).replace("\r\n", "\n")));
        }
    }
    let data = open.get(png).or_else(|| Some(as_file(&open.get(CF_DIBV5.0 as u32).or_else(|| open.get(CF_DIB.0 as u32))?)))?;
    // The rest takes a while, and other apps want the clipboard too.
    drop(open);
    let image = picture::decode(&data).ok()?;
    let png = picture::encode(&image, Kind::Png).ok().filter(|p| p.len() <= LARGEST)?;
    Some(Copied::Picture { png, width: image.width, height: image.height })
}

/// The clipboard holds a BMP file without the first 14 bytes.
fn as_file(dib: &[u8]) -> Vec<u8> {
    let number = |at: usize| dib.get(at..at + 4).map_or(0, |b| u32::from_le_bytes([b[0], b[1], b[2], b[3]]));
    let (header, bits, packing, used) = (number(0), number(12) >> 16, number(16), number(32));
    let masks = if packing == 3 && header == 40 { 12 } else { 0 };
    let table = if bits <= 8 && used == 0 { 1u32 << bits.min(8) } else { used.min(256) } * 4;
    let mut file = b"BM".to_vec();
    file.extend((dib.len() as u32 + 14).to_le_bytes());
    file.extend([0; 4]);
    file.extend((14 + header + masks + table).to_le_bytes());
    file.extend(dib);
    file
}

pub(crate) fn drop_files(paths: &[PathBuf]) -> Vec<u8> {
    let head = DROPFILES { pFiles: size_of::<DROPFILES>() as u32, pt: POINT::default(), fNC: false.into(), fWide: true.into() };
    // SAFETY: a plain struct of numbers without gaps.
    let mut bytes = unsafe { std::slice::from_raw_parts((&raw const head).cast::<u8>(), size_of::<DROPFILES>()) }.to_vec();
    for path in paths {
        bytes.extend(wide_path(path).into_iter().flat_map(u16::to_le_bytes));
    }
    bytes.extend([0, 0]);
    bytes
}

pub fn write(copied: &Copied) -> bool {
    // Made before the clipboard is taken, because it can take a while.
    let (format, bytes, second) = match copied {
        Copied::Text(text) => (CF_UNICODETEXT.0 as u32, text_bytes(text), None),
        Copied::Files(paths) => (CF_HDROP.0 as u32, drop_files(paths), None),
        Copied::Picture { png, .. } => {
            // Many apps only take the old format.
            let old = picture::decode(png).ok().map(|image| to_dib(&image));
            (unsafe { RegisterClipboardFormatW(w!("PNG")) }, png.clone(), old)
        }
    };
    let Some(open) = Open::new(None) else { return false };
    if unsafe { EmptyClipboard() }.is_err() {
        return false;
    }
    let done = open.put(format, &bytes);
    second.is_none_or(|old| open.put(CF_DIB.0 as u32, &old)) && done
}

/// 32 bits for a pixel, the last line first.
fn to_dib(image: &picture::Image) -> Vec<u8> {
    let mut out = Vec::with_capacity(40 + image.bytes.len());
    for number in [40, image.width, image.height, 1 | 32 << 16, 0, image.bytes.len() as u32, 0, 0, 0, 0] {
        out.extend(number.to_le_bytes());
    }
    for line in image.bytes.chunks_exact(image.width as usize * 4).rev() {
        out.extend(line);
    }
    out
}
