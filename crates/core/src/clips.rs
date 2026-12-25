//! What was copied, newest first. Kept in a folder: one list, and a file for each picture.

use std::hash::{DefaultHasher, Hash, Hasher};
use std::path::{Path, PathBuf};
use std::{fs, io};

use serde::{Deserialize, Serialize};

use crate::settings::write_atomically;

const LIST: &str = "clips.json";
/// A longer text is a file by another name, and would slow the list down.
const LONGEST: usize = 1 << 20;

/// What the clipboard holds.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Copied {
    Text(String),
    /// A PNG and its size in pixels.
    Picture {
        png: Vec<u8>,
        width: u32,
        height: u32,
    },
    Files(Vec<PathBuf>),
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum What {
    Text {
        text: String,
    },
    /// `file` is a name in the folder.
    Picture {
        file: String,
        width: u32,
        height: u32,
    },
    Files {
        paths: Vec<PathBuf>,
    },
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Clip {
    pub id: u64,
    #[serde(flatten)]
    pub what: What,
}

pub struct Clips {
    folder: PathBuf,
    list: Vec<Clip>,
}

impl Clips {
    /// Pictures that have gone from the folder leave the list.
    pub fn open(folder: &Path) -> Self {
        let saved = fs::read(folder.join(LIST)).ok();
        let mut list: Vec<Clip> = saved.and_then(|d| serde_json::from_slice(&d).ok()).unwrap_or_default();
        list.retain(|c| !matches!(&c.what, What::Picture { file, .. } if !folder.join(file).is_file()));
        Self { folder: folder.into(), list }
    }

    pub fn list(&self) -> &[Clip] {
        &self.list
    }

    /// Puts it first. The same thing copied again moves up and is not kept twice.
    /// `false` when there is nothing to keep.
    pub fn add(&mut self, copied: Copied, limit: usize) -> io::Result<bool> {
        let what = match copied {
            Copied::Text(text) if text.trim().is_empty() || text.len() > LONGEST => return Ok(false),
            Copied::Files(paths) if paths.is_empty() => return Ok(false),
            Copied::Text(text) => What::Text { text },
            Copied::Files(paths) => What::Files { paths },
            Copied::Picture { png, width, height } => {
                let mut hash = DefaultHasher::new();
                png.hash(&mut hash);
                let file = format!("{:016x}.png", hash.finish());
                if !self.folder.join(&file).is_file() {
                    write_atomically(&self.folder.join(&file), &png)?;
                }
                What::Picture { file, width, height }
            }
        };
        let id = self.list.iter().map(|c| c.id).max().unwrap_or(0) + 1;
        let same = self.list.iter().position(|c| c.what == what);
        let clip = same.map(|i| self.list.remove(i)).unwrap_or(Clip { id, what });
        self.list.insert(0, clip);
        self.shorten(limit)?;
        Ok(true)
    }

    /// Puts a clip first, because it was used again.
    pub fn raise(&mut self, id: u64) -> io::Result<()> {
        if let Some(i) = self.list.iter().position(|c| c.id == id) {
            self.list[..=i].rotate_right(1);
        }
        self.forget(Vec::new())
    }

    pub fn get(&self, id: u64) -> Option<Copied> {
        Some(match &self.list.iter().find(|c| c.id == id)?.what {
            What::Text { text } => Copied::Text(text.clone()),
            What::Files { paths } => Copied::Files(paths.clone()),
            What::Picture { file, width, height } => {
                Copied::Picture { png: fs::read(self.folder.join(file)).ok()?, width: *width, height: *height }
            }
        })
    }

    /// The picture of a clip, or its first file.
    pub fn path(&self, id: u64) -> Option<PathBuf> {
        match &self.list.iter().find(|c| c.id == id)?.what {
            What::Text { .. } => None,
            What::Files { paths } => paths.first().cloned(),
            What::Picture { file, .. } => Some(self.folder.join(file)),
        }
    }

    pub fn remove(&mut self, id: u64) -> io::Result<()> {
        let (gone, kept) = std::mem::take(&mut self.list).into_iter().partition(|c| c.id == id);
        self.list = kept;
        self.forget(gone)
    }

    /// Keeps the newest ones.
    pub fn shorten(&mut self, limit: usize) -> io::Result<()> {
        let gone = self.list.split_off(limit.min(self.list.len()));
        self.forget(gone)
    }

    fn forget(&self, gone: Vec<Clip>) -> io::Result<()> {
        // The list first: a picture without a line is harmless, a line without one is not.
        write_atomically(&self.folder.join(LIST), &serde_json::to_vec(&self.list)?)?;
        for clip in gone {
            if let What::Picture { file, .. } = clip.what {
                match fs::remove_file(self.folder.join(file)) {
                    Err(e) if e.kind() != io::ErrorKind::NotFound => return Err(e),
                    _ => {}
                }
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn text(t: &str) -> Copied {
        Copied::Text(t.into())
    }

    fn picture(byte: u8) -> Copied {
        Copied::Picture { png: vec![byte; 9], width: 3, height: 3 }
    }

    #[test]
    fn the_newest_is_first_and_nothing_is_kept_twice() {
        let folder = tempfile::tempdir().unwrap();
        let mut clips = Clips::open(folder.path());
        for copied in [text("one"), picture(1), text("two"), text("one"), picture(1)] {
            assert!(clips.add(copied, 9).unwrap());
        }
        assert!(!clips.add(text(" \n"), 9).unwrap());
        assert!(!clips.add(text(&"x".repeat(LONGEST + 1)), 9).unwrap());
        let ids: Vec<u64> = clips.list().iter().map(|c| c.id).collect();
        assert_eq!(ids, [2, 1, 3]);
        assert_eq!(clips.get(2), Some(picture(1)));
        clips.raise(3).unwrap();
        let ids: Vec<u64> = clips.list().iter().map(|c| c.id).collect();
        assert_eq!(ids, [3, 2, 1]);
        assert_eq!(Clips::open(folder.path()).list(), clips.list());
    }

    #[test]
    fn what_leaves_the_list_leaves_the_disk() {
        let folder = tempfile::tempdir().unwrap();
        let pictures = || {
            fs::read_dir(folder.path())
                .unwrap()
                .filter(|e| e.as_ref().unwrap().path().extension().is_some_and(|e| e == "png"))
                .count()
        };
        let mut clips = Clips::open(folder.path());
        for i in 0..4 {
            clips.add(picture(i), 3).unwrap();
        }
        assert_eq!((clips.list().len(), pictures()), (3, 3));
        clips.remove(clips.list()[0].id).unwrap();
        assert_eq!(pictures(), 2);
        let left = clips.path(clips.list()[0].id).unwrap();
        fs::remove_file(left).unwrap();
        assert_eq!(Clips::open(folder.path()).list().len(), 1);
        let mut clips = Clips::open(folder.path());
        clips.shorten(0).unwrap();
        assert_eq!((clips.list().len(), pictures()), (0, 0));
    }
}
