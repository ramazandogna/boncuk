//! Names of recordings and when their time is up.

use std::path::{Path, PathBuf};

use serde::Serialize;

use crate::settings::KeepHours;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum Media {
    Video,
    Sound,
    Picture,
}

impl Media {
    /// What Boncuk can open, by extension.
    pub fn of(path: &Path) -> Option<Self> {
        match path.extension()?.to_str()?.to_ascii_lowercase().as_str() {
            "mp4" | "mov" | "m4v" => Some(Self::Video),
            "m4a" | "mp3" | "wav" => Some(Self::Sound),
            "png" | "jpg" | "jpeg" | "heic" | "heif" | "gif" | "tiff" | "tif" | "webp" | "bmp" => Some(Self::Picture),
            _ => None,
        }
    }
}

/// True when a recording has been kept as long as was asked.
pub fn is_expired(created: u64, now: u64, keep: KeepHours) -> bool {
    keep.seconds().is_some_and(|limit| now.saturating_sub(created) >= limit)
}

/// The next picture in the same folder, or the one before. After the last comes the first.
pub fn beside(path: &Path, back: bool) -> std::io::Result<Option<PathBuf>> {
    let Some(folder) = path.parent() else { return Ok(None) };
    let mut all: Vec<PathBuf> = std::fs::read_dir(folder)?
        .filter_map(|entry| Some(entry.ok()?.path()))
        .filter(|p| Media::of(p) == Some(Media::Picture) && !p.file_name().is_some_and(|n| n.to_string_lossy().starts_with('.')))
        .collect();
    all.sort_by_cached_key(|p| in_order(&p.file_name().unwrap_or_default().to_string_lossy()));
    let Some(at) = all.iter().position(|p| p.file_name() == path.file_name()) else { return Ok(None) };
    let next = (at + if back { all.len() - 1 } else { 1 }) % all.len();
    Ok((next != at).then(|| all.swap_remove(next)))
}

/// Picture 2 comes before picture 10, as in Finder.
fn in_order(name: &str) -> Vec<(u64, String)> {
    let mut parts = vec![(0u64, String::new())];
    let mut was_digit = false;
    for c in name.to_lowercase().chars() {
        let digit = c.to_digit(10);
        if digit.is_some() && !was_digit {
            parts.push((0, String::new()));
        }
        was_digit = digit.is_some();
        let last = parts.last_mut().expect("there is always one");
        match digit {
            Some(d) => last.0 = last.0.saturating_mul(10).saturating_add(d as u64),
            None => last.1.push(c),
        }
    }
    parts
}

/// `name.ext` in the folder, or `name 2.ext` and so on. Never an existing file.
pub fn free_path(folder: &Path, name: &str, extension: &str) -> PathBuf {
    let safe: String = name.chars().map(|c| if matches!(c, '/' | ':' | '\0') { '-' } else { c }).collect();
    (1..)
        .map(|n| match n {
            1 => folder.join(format!("{safe}.{extension}")),
            n => folder.join(format!("{safe} {n}.{extension}")),
        })
        .find(|path| !path.exists())
        .expect("some number is free")
}

/// Moves a file, also to another disk. The target is never replaced.
pub fn move_file(from: &Path, to: &Path) -> crate::Result<()> {
    if to.exists() {
        return Err("a file with this name exists".into());
    }
    if let Some(folder) = to.parent() {
        std::fs::create_dir_all(folder).map_err(|e| e.to_string())?;
    }
    if std::fs::rename(from, to).is_ok() {
        return Ok(());
    }
    std::fs::copy(from, to).map_err(|e| e.to_string())?;
    std::fs::remove_file(from).map_err(|e| e.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pictures_follow_each_other_like_in_finder() {
        let folder = tempfile::tempdir().unwrap();
        for name in ["Resim 10.png", "resim 2.JPG", "Resim 1.png", "not a picture.txt", ".hidden.png"] {
            std::fs::write(folder.path().join(name), "").unwrap();
        }
        let after = |name: &str, back| {
            let next = beside(&folder.path().join(name), back).unwrap();
            next.map(|p| p.file_name().unwrap().to_string_lossy().into_owned())
        };
        assert_eq!(after("Resim 1.png", false).as_deref(), Some("resim 2.JPG"));
        assert_eq!(after("resim 2.JPG", false).as_deref(), Some("Resim 10.png"));
        assert_eq!(after("Resim 10.png", false).as_deref(), Some("Resim 1.png"));
        assert_eq!(after("Resim 1.png", true).as_deref(), Some("Resim 10.png"));
        assert_eq!(after("gone.png", false), None);
    }

    #[test]
    fn expires_only_after_the_whole_time() {
        let day = KeepHours::try_from(24).unwrap();
        assert!(!is_expired(1000, 1000 + 86_399, day));
        assert!(is_expired(1000, 1000 + 86_400, day));
        assert!(!is_expired(0, u64::MAX, KeepHours::ALWAYS));
        // A clock set back must not throw anything away.
        assert!(!is_expired(5000, 1000, day));
    }

    #[test]
    fn never_picks_a_name_in_use() {
        let folder = tempfile::tempdir().unwrap();
        let first = free_path(folder.path(), "a/b", "mp4");
        assert_eq!(first.file_name().unwrap(), "a-b.mp4");
        std::fs::write(&first, "").unwrap();
        assert_eq!(free_path(folder.path(), "a/b", "mp4").file_name().unwrap(), "a-b 2.mp4");
    }

    #[test]
    fn knows_its_formats() {
        assert_eq!(Media::of(Path::new("x.MOV")), Some(Media::Video));
        assert_eq!(Media::of(Path::new("x.mkv")), None);
    }
}
