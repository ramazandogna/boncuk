//! Clipboard, Recycle Bin, permissions and the other small things Windows does for us.

use std::cell::RefCell;
use std::collections::HashMap;
use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::time::Duration;

use boncuk_core::clips::Copied;
use serde::{Deserialize, Serialize};
use windows::Data::Xml::Dom::XmlDocument;
use windows::UI::Notifications::{NotificationSetting, ToastNotification, ToastNotificationManager};
use windows::Win32::Globalization::{GetUserDefaultGeoName, GetUserPreferredUILanguages, MUI_LANGUAGE_NAME};
use windows::Win32::Media::Audio::{PlaySoundW, SND_ASYNC, SND_MEMORY, SND_NODEFAULT};
use windows::Win32::Storage::FileSystem::GetDiskFreeSpaceExW;
use windows::Win32::System::Com::Urlmon::URLOpenBlockingStreamW;
use windows::Win32::System::Registry::*;
use windows::Win32::System::SystemInformation::GetLocalTime;
use windows::Win32::UI::Shell::*;
use windows::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;
use windows::core::{HSTRING, PCWSTR, PWSTR, h, w};

use crate::Result;
use crate::view::Main;
use crate::win::{ready, text, wide, wide_path};

/// Puts the file itself on the clipboard, ready to paste into Explorer, a mail or a chat.
pub fn copy_file(path: &Path) -> bool {
    crate::clipboard::write(&Copied::Files(vec![path.into()]))
}

/// Into the Recycle Bin. Where there is none, as on some USB sticks, Windows asks first.
pub fn move_to_trash(path: &Path) -> Result<()> {
    if !path.exists() {
        return Err("the file is gone".into());
    }
    let mut from = wide_path(path);
    from.push(0);
    let mut job = SHFILEOPSTRUCTW {
        wFunc: FO_DELETE,
        pFrom: PCWSTR(from.as_ptr()),
        fFlags: (FOF_ALLOWUNDO | FOF_NOCONFIRMATION | FOF_WANTNUKEWARNING | FOF_NOERRORUI).0 as u16,
        ..Default::default()
    };
    let failed = unsafe { SHFileOperationW(&mut job) };
    if failed != 0 || job.fAnyOperationsAborted.as_bool() {
        return Err(format!("the file was not moved to the Recycle Bin ({failed:#x})"));
    }
    Ok(())
}

pub fn show_in_finder(path: &Path) {
    let name = wide_path(path);
    // This opens a folder window that has the file selected.
    let shown = ready().and_then(|()| unsafe {
        let item = ILCreateFromPathW(PCWSTR(name.as_ptr()));
        if item.is_null() {
            return Err("the file is gone".to_string());
        }
        let shown = SHOpenFolderAndSelectItems(item, None, 0).map_err(text);
        ILFree(Some(item));
        shown
    });
    if let (Err(_), Some(folder)) = (shown, path.parent()) {
        open(&wide_path(folder));
    }
}

pub fn open_link(link: &str) {
    open(&wide(link));
}

fn open(what: &[u16]) {
    unsafe { ShellExecuteW(None, w!("open"), PCWSTR(what.as_ptr()), None, None, SW_SHOWNORMAL) };
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Permission {
    Screen,
    Microphone,
    Camera,
    Notifications,
    /// Pressing Ctrl+V in the app in front.
    Paste,
}

/// What Windows thinks of a permission.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum Grant {
    Granted,
    Unasked,
    /// Only the person can change it, in Settings.
    Denied,
}

impl Permission {
    /// Windows does not ask for an app like ours. It has one switch for all of them.
    pub fn state(self) -> Grant {
        let name = match self {
            Self::Screen | Self::Paste => return Grant::Granted,
            Self::Microphone => "microphone",
            Self::Camera => "webcam",
            Self::Notifications => return notes_state(),
        };
        let store = format!(r"Software\Microsoft\Windows\CurrentVersion\CapabilityAccessManager\ConsentStore\{name}");
        let places = [
            (HKEY_LOCAL_MACHINE, store.clone()),
            (HKEY_CURRENT_USER, store.clone()),
            (HKEY_CURRENT_USER, format!(r"{store}\NonPackaged")),
        ];
        let denied = places.iter().any(|(root, key)| registry(*root, key, "Value").as_deref() == Some("Deny"));
        if denied { Grant::Denied } else { Grant::Granted }
    }

    pub fn granted(self) -> bool {
        self.state() == Grant::Granted
    }

    /// Nothing can be asked here, so this only looks.
    pub fn ask(self) -> bool {
        self.granted()
    }

    pub fn open_settings(self) {
        open_link(match self {
            Self::Screen | Self::Paste => "ms-settings:privacy",
            Self::Microphone => "ms-settings:privacy-microphone",
            Self::Camera => "ms-settings:privacy-webcam",
            Self::Notifications => "ms-settings:notifications",
        });
    }
}

/// Where the person can let us write into the Documents folder again.
pub fn open_folder_settings() {
    open_link("windowsdefender://ransomwareprotection");
}

/// Bytes that can still be written where `path` is.
pub fn free_space(path: &Path) -> Option<u64> {
    let name = wide_path(path);
    let mut free = 0;
    unsafe { GetDiskFreeSpaceExW(PCWSTR(name.as_ptr()), Some(&mut free), None, None) }.ok()?;
    Some(free)
}

/// A second, hidden part of the file, which NTFS keeps with it.
fn mark_of(path: &Path) -> PathBuf {
    let mut name: OsString = path.into();
    name.push(":com.ramazandogna.boncuk");
    name.into()
}

/// Marks a file as made by Boncuk. The mark stays when the file is renamed, and
/// only marked files are ever thrown away when their time is up.
pub fn mark(path: &Path) -> Result<()> {
    if !path.is_file() {
        return Err("the file is gone".into());
    }
    std::fs::write(mark_of(path), b"1").map_err(|e| e.to_string())
}

pub fn is_marked(path: &Path) -> bool {
    std::fs::File::open(mark_of(path)).is_ok()
}

const RUN: &str = r"Software\Microsoft\Windows\CurrentVersion\Run";

/// Starts or stops opening Boncuk when the person signs in.
pub fn open_at_login(on: bool) -> Result<()> {
    let key = wide(RUN);
    let name = w!("Boncuk");
    unsafe {
        if !on {
            if registry(HKEY_CURRENT_USER, RUN, "Boncuk").is_some() {
                return RegDeleteKeyValueW(HKEY_CURRENT_USER, PCWSTR(key.as_ptr()), name).ok().map_err(text);
            }
            return Ok(());
        }
        let us = std::env::current_exe().map_err(|e| e.to_string())?;
        let line = wide(&format!("\"{}\"", us.display()));
        let bytes = (line.len() * 2) as u32;
        RegSetKeyValueW(HKEY_CURRENT_USER, PCWSTR(key.as_ptr()), name, REG_SZ.0, Some(line.as_ptr().cast()), bytes)
            .ok()
            .map_err(text)
    }
}

fn registry(root: HKEY, key: &str, name: &str) -> Option<String> {
    let (key, name) = (wide(key), wide(name));
    let mut out = vec![0u16; 1024];
    let mut bytes = (out.len() * 2) as u32;
    let (key, name) = (PCWSTR(key.as_ptr()), PCWSTR(name.as_ptr()));
    unsafe { RegGetValueW(root, key, name, RRF_RT_REG_SZ, None, Some(out.as_mut_ptr().cast()), Some(&mut bytes)) }.ok().ok()?;
    let end = out.iter().position(|c| *c == 0)?;
    Some(String::from_utf16_lossy(&out[..end]))
}

/// The person has chosen light or dark for apps.
pub(crate) fn is_dark() -> bool {
    let mut light = 1u32;
    let mut bytes = 4;
    let key = w!(r"Software\Microsoft\Windows\CurrentVersion\Themes\Personalize");
    let name = w!("AppsUseLightTheme");
    let read =
        unsafe { RegGetValueW(HKEY_CURRENT_USER, key, name, RRF_RT_REG_DWORD, None, Some((&raw mut light).cast()), Some(&mut bytes)) };
    read.is_ok() && light == 0
}

/// What Boncuk offers to open by itself: every sound and video its player can play.
const MEDIA: [&str; 6] = [".mp4", ".mov", ".m4v", ".m4a", ".mp3", ".wav"];

/// Every picture that its viewer can show.
const PICTURES: [&str; 6] = [".png", ".jpg", ".jpeg", ".gif", ".webp", ".bmp"];

/// Whether all of them open in this app.
pub fn opens_here(pictures: bool) -> bool {
    let Ok(us) = std::env::current_exe() else { return false };
    let kinds: &[&str] = if pictures { &PICTURES } else { &MEDIA };
    kinds.iter().all(|kind| {
        let kind = wide(kind);
        let mut name = vec![0u16; 1024];
        let mut length = name.len() as u32;
        let asked = unsafe {
            let (kind, out) = (PCWSTR(kind.as_ptr()), PWSTR(name.as_mut_ptr()));
            AssocQueryStringW(ASSOCF_NONE, ASSOCSTR_EXECUTABLE, kind, None, Some(out), &mut length)
        };
        let end = name.iter().position(|c| *c == 0).unwrap_or(0);
        asked.is_ok() && String::from_utf16_lossy(&name[..end]).eq_ignore_ascii_case(&us.to_string_lossy())
    })
}

/// Only the person can choose this on Windows. This opens the page where they do.
pub fn open_here(_pictures: bool) -> Result<()> {
    open_link("ms-settings:defaultapps");
    Ok(())
}

/// Only the trackpads of a Mac can tap.
pub fn tap() {}

thread_local! {
    static SOUNDS: RefCell<HashMap<(&'static str, u8), Vec<u8>>> = RefCell::default();
}

/// Plays a short interface sound and returns its length.
pub fn play(_: Main, name: &'static str, data: &'static [u8], volume: f32) -> Duration {
    // Windows plays from our memory while we go on, so every loudness is kept.
    let step = (volume.clamp(0.0, 1.0) * 16.0).round() as u8;
    SOUNDS.with_borrow_mut(|sounds| {
        let sound = sounds.entry((name, step)).or_insert_with(|| quieter(data, step as f32 / 16.0));
        let place = PCWSTR(sound.as_ptr().cast());
        let _ = unsafe { PlaySoundW(place, None, SND_MEMORY | SND_ASYNC | SND_NODEFAULT) };
    });
    let rate = data.get(28..32).map_or(0, |b| u32::from_le_bytes([b[0], b[1], b[2], b[3]]));
    let length = samples_of(data).map_or(0, |r| r.len());
    Duration::from_secs_f64(length as f64 / rate.max(1) as f64)
}

/// Where the samples are in a WAV file.
fn samples_of(data: &[u8]) -> Option<std::ops::Range<usize>> {
    let mut at = 12;
    while let Some(head) = data.get(at..at + 8) {
        let length = u32::from_le_bytes([head[4], head[5], head[6], head[7]]) as usize;
        if &head[..4] == b"data" {
            return Some(at + 8..(at + 8 + length).min(data.len()));
        }
        at += 8 + length + length % 2;
    }
    None
}

fn quieter(data: &[u8], volume: f32) -> Vec<u8> {
    let mut out = data.to_vec();
    if let Some(range) = samples_of(data) {
        for pair in out[range].chunks_exact_mut(2) {
            let value = i16::from_le_bytes([pair[0], pair[1]]) as f32 * volume;
            pair.copy_from_slice(&(value as i16).to_le_bytes());
        }
    }
    out
}

/// The first language of Windows, like `tr-TR`.
pub fn language() -> String {
    let (mut count, mut length) = (0, 0);
    unsafe {
        let _ = GetUserPreferredUILanguages(MUI_LANGUAGE_NAME, &mut count, None, &mut length);
        let mut names = vec![0u16; length as usize + 1];
        length = names.len() as u32;
        let list = PWSTR(names.as_mut_ptr());
        if GetUserPreferredUILanguages(MUI_LANGUAGE_NAME, &mut count, Some(list), &mut length).is_err() {
            return "en".into();
        }
        let end = names.iter().position(|c| *c == 0).unwrap_or(0);
        if end == 0 { "en".into() } else { String::from_utf16_lossy(&names[..end]) }
    }
}

/// The two letters of the country that the person chose for Windows.
pub fn country() -> String {
    let mut name = [0u16; 16];
    let length = unsafe { GetUserDefaultGeoName(&mut name) };
    // The length counts the zero at the end.
    String::from_utf16_lossy(&name[..(length.max(1) as usize - 1).min(name.len())])
}

/// Our name for the notifications. The installer gives it to the entry in the start menu.
const APP: &HSTRING = h!("com.ramazandogna.boncuk");

fn notes_state() -> Grant {
    let setting = ToastNotificationManager::CreateToastNotifierWithId(APP).and_then(|n| n.Setting());
    // A Windows that does not know us yet says so with an error. It shows them all the same.
    if setting.is_ok_and(|s| s != NotificationSetting::Enabled) { Grant::Denied } else { Grant::Granted }
}

/// Says something in the corner of the screen. A click opens `link`.
pub fn notify(id: &str, title: &str, text: &str, link: Option<&str>) {
    let safe = |s: &str| s.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;").replace('"', "&quot;");
    let opens = link.map_or(String::new(), |link| format!(r#" activationType="protocol" launch="{}""#, safe(link)));
    let page = format!(
        r#"<toast{opens}><visual><binding template="ToastGeneric"><text>{}</text><text>{}</text></binding></visual></toast>"#,
        safe(title),
        safe(text)
    );
    let show = || -> windows::core::Result<()> {
        let document = XmlDocument::new()?;
        document.LoadXml(&HSTRING::from(page))?;
        let toast = ToastNotification::CreateToastNotification(&document)?;
        toast.SetTag(&HSTRING::from(id.chars().take(60).collect::<String>()))?;
        ToastNotificationManager::CreateToastNotifierWithId(APP)?.Show(&toast)
    };
    if let Err(e) = show() {
        eprintln!("the notification was not shown: {e}");
    }
}

/// On Windows the link of a notification opens without us.
pub fn answer_notes(_: impl Fn() + Send + Sync + 'static) {}

/// Reads a small public file. Sends nothing about the person or the computer.
pub fn fetch(link: &str) -> Option<Vec<u8>> {
    ready().ok()?;
    let link = wide(link);
    let mut out = Vec::new();
    unsafe {
        let mut stream = None;
        URLOpenBlockingStreamW(None, PCWSTR(link.as_ptr()), &mut stream, 0, None).ok()?;
        let stream = stream?;
        let mut piece = vec![0u8; 16 << 10];
        loop {
            let mut read = 0;
            let answer = stream.Read(piece.as_mut_ptr().cast(), piece.len() as u32, Some(&mut read));
            out.extend(&piece[..read as usize]);
            if answer.is_err() || read == 0 || out.len() > 4 << 20 {
                break;
            }
        }
    }
    (!out.is_empty()).then_some(out)
}

/// Year, month, day, hour and minute on the wall clock.
pub fn local_time() -> [i32; 5] {
    let at = unsafe { GetLocalTime() };
    [at.wYear, at.wMonth, at.wDay, at.wHour, at.wMinute].map(i32::from)
}
