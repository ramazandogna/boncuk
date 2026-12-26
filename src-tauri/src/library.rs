//! The list of recordings: the marked files in the folders of Boncuk, newest first.
//!
//! There is no database. A file that is renamed stays, one that is deleted in
//! Finder is gone from the list, and nothing without our mark is ever touched.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::{SystemTime, UNIX_EPOCH};

use boncuk_core::library::{Media, is_expired};
use boncuk_core::settings::KeepHours;
use boncuk_host::{media, picture, system};
use serde::Serialize;

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Entry {
    pub path: PathBuf,
    pub name: String,
    pub media: Media,
    pub bytes: u64,
    pub seconds: f64,
    pub width: u32,
    pub height: u32,
    pub frame_rate: f32,
    pub created: u64,
}

#[derive(Default)]
pub struct Library {
    /// What was read before, by path. Checked against the size and the date.
    known: Mutex<HashMap<PathBuf, (u64, SystemTime, Entry)>>,
}

fn seconds(time: SystemTime) -> u64 {
    time.duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs())
}

pub fn now() -> u64 {
    seconds(SystemTime::now())
}

impl Library {
    pub fn describe(&self, path: &Path) -> Result<Entry, String> {
        let kind = Media::of(path).ok_or("this format is not supported")?;
        let about = std::fs::metadata(path).map_err(|_| "the file is gone")?;
        let changed = about.modified().unwrap_or(UNIX_EPOCH);
        if let Some((bytes, time, entry)) = self.known.lock().unwrap().get(path)
            && (*bytes, *time) == (about.len(), changed)
        {
            return Ok(entry.clone());
        }
        let mut entry = Entry {
            path: path.into(),
            name: path.file_stem().unwrap_or_default().to_string_lossy().into(),
            media: kind,
            bytes: about.len(),
            seconds: 0.0,
            width: 0,
            height: 0,
            frame_rate: 0.0,
            created: seconds(about.created().unwrap_or(changed)),
        };
        if kind == Media::Picture {
            (entry.width, entry.height) = picture::size(path)?;
        } else {
            let read = media::describe(path)?;
            (entry.seconds, entry.width, entry.height) = (read.seconds, read.width, read.height);
            entry.frame_rate = read.frame_rate;
        }
        self.known.lock().unwrap().insert(path.into(), (about.len(), changed, entry.clone()));
        Ok(entry)
    }

    pub fn list(&self, folders: &[PathBuf]) -> Vec<Entry> {
        let mut entries: Vec<_> = marked(folders).filter_map(|p| self.describe(&p).ok()).collect();
        entries.sort_by_key(|e| std::cmp::Reverse((e.created, e.path.clone())));
        entries
    }
}

fn marked(folders: &[PathBuf]) -> impl Iterator<Item = PathBuf> {
    folders
        .iter()
        .filter_map(|f| std::fs::read_dir(f).ok())
        .flatten()
        .flatten()
        .map(|e| e.path())
        .filter(|p| system::is_marked(p))
}

/// Moves recordings to the Trash whose time is up.
pub fn throw_away_old(folders: &[PathBuf], keep: KeepHours) {
    for path in marked(folders) {
        let Ok(created) = std::fs::metadata(&path).and_then(|a| a.created()) else { continue };
        if is_expired(seconds(created), now(), keep)
            && let Err(e) = system::move_to_trash(&path)
        {
            eprintln!("could not move an old recording to the Trash: {e}");
        }
    }
}
