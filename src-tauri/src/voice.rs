//! The voice take being worked on, kept on disk after every change.

use std::collections::HashMap;
use std::ops::Range;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use boncuk_core::audio::{Bars, Clip, Polish, render};
use boncuk_core::settings::{Loudness, Noise, write_atomically};
use boncuk_core::take::{BARS_PER_SECOND, Part, SECOND, Take, bar_time};
use boncuk_core::wav::Reader;
use boncuk_host::voice::Voice;
use serde::{Deserialize, Serialize};

const NOTE: &str = "take.json";

#[derive(Default, Serialize, Deserialize)]
pub struct Desk {
    take: Take,
    /// The waveform of each raw file that was ever added, also of those undone since.
    bars: HashMap<String, Vec<f32>>,
    #[serde(skip)]
    folder: PathBuf,
}

/// A part being spoken.
pub struct Speaking {
    pub voice: Voice,
    pub file: String,
    pub bars: Arc<Mutex<Vec<f32>>>,
    /// `None` records over as much as is said.
    pub range: Range<u64>,
    pub over: bool,
}

impl Desk {
    /// Opens the take that was left, and adds what was being said during a crash.
    pub fn open(folder: &Path) -> Self {
        let saved = std::fs::read(folder.join(NOTE)).ok();
        let mut desk: Self = saved.and_then(|d| serde_json::from_slice(&d).ok()).unwrap_or_default();
        desk.folder = folder.into();
        let mut lost: Vec<String> = std::fs::read_dir(folder)
            .into_iter()
            .flatten()
            .flatten()
            .map(|e| e.file_name().to_string_lossy().into_owned())
            .filter(|n| n.starts_with("voice-") && n.ends_with(".wav") && !desk.bars.contains_key(n))
            .collect();
        lost.sort();
        for file in lost {
            if let Ok((length, bars)) = read_bars(&folder.join(&file)) {
                let end = desk.take.length();
                desk.add(file, length, bars, end..end);
            }
        }
        desk
    }

    pub fn exists(&self) -> bool {
        self.take.length() > 0 || self.take.can_undo()
    }

    pub fn can_undo(&self) -> bool {
        self.take.can_undo()
    }

    pub fn length(&self) -> u64 {
        self.take.length()
    }

    pub fn new_file(&self) -> Result<(String, PathBuf), String> {
        std::fs::create_dir_all(&self.folder).map_err(|e| e.to_string())?;
        let millis = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_millis());
        let name = format!("voice-{millis}.wav");
        let path = self.folder.join(&name);
        Ok((name, path))
    }

    pub fn add(&mut self, file: String, length: u64, bars: Vec<f32>, range: Range<u64>) {
        self.bars.insert(file.clone(), bars);
        self.take.replace(range, Some(Part { file, start: 0, length }));
        self.save();
    }

    pub fn cut(&mut self, range: Range<u64>) {
        self.take.replace(range, None);
        self.save();
    }

    pub fn undo(&mut self) {
        if self.take.undo() {
            self.save();
        }
    }

    fn save(&self) {
        let done = serde_json::to_vec(self).map_err(Into::into).and_then(|d| write_atomically(&self.folder.join(NOTE), &d));
        if let Err(e) = done {
            eprintln!("the voice take could not be saved: {e}");
        }
    }

    /// One bar for each twelfth of a second of what is heard now.
    pub fn waveform(&self) -> Vec<f32> {
        let count = self.take.length() * BARS_PER_SECOND / SECOND;
        (0..count)
            .map(|bar| {
                let place = self.take.locate(bar_time(bar) + SECOND / BARS_PER_SECOND / 2);
                place
                    .and_then(|(file, time)| self.bars.get(file)?.get((time * BARS_PER_SECOND / SECOND) as usize).copied())
                    .unwrap_or(0.0)
            })
            .collect()
    }

    /// From a bar of the waveform to a time. The last bar means the very end.
    pub fn time_of(&self, bar: u64) -> u64 {
        let end = self.take.length();
        if bar >= end * BARS_PER_SECOND / SECOND { end } else { bar_time(bar) }
    }

    /// The bar at a time.
    pub fn bar_of(&self, time: u64) -> u64 {
        time.min(self.take.length()) * BARS_PER_SECOND / SECOND
    }

    fn clips(&self) -> Vec<Clip> {
        let mut at = 0;
        let place = |p: &Part| {
            let clip = Clip { file: self.folder.join(&p.file), start: p.start, length: p.length, at };
            at += p.length;
            clip
        };
        self.take.parts().iter().map(place).collect()
    }

    /// The take as it is, for listening.
    pub fn preview(&self) -> Result<PathBuf, String> {
        let plain = Polish { noise: Noise::Off, loudness: Loudness::Untouched, soften_plosives: false };
        self.render(plain, "preview.wav", &|_| true)
    }

    pub fn render(&self, polish: Polish, name: &str, progress: &dyn Fn(f64) -> bool) -> Result<PathBuf, String> {
        let out = self.folder.join(name);
        let _ = std::fs::remove_file(&out);
        render(&self.clips(), &[], self.take.length(), polish, &out, progress).map_err(|e| e.to_string())?;
        Ok(out)
    }

    pub fn folder(&self) -> &Path {
        &self.folder
    }
}

fn read_bars(path: &Path) -> std::io::Result<(u64, Vec<f32>)> {
    let mut reader = Reader::open(path)?;
    let format = reader.format();
    let (mut meter, mut bars) = (Bars::new(format), Vec::new());
    for start in (0..reader.frames()).step_by(format.rate as usize) {
        meter.add(&reader.read(start, format.rate as usize)?, |b| bars.push(b));
    }
    Ok((reader.frames() * SECOND / format.rate as u64, bars))
}

#[cfg(test)]
mod tests {
    use super::*;
    use boncuk_core::wav::{Format, Writer};

    fn speak(path: &Path, seconds: usize, size: f32) {
        let mut w = Writer::create(path, Format { rate: 12_000, channels: 1 }).unwrap();
        w.write(&vec![size; 12_000 * seconds]).unwrap();
        w.finish().unwrap();
    }

    #[test]
    fn a_take_survives_a_restart_and_a_crash() {
        let folder = std::env::temp_dir().join(format!("boncuk-voice-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&folder);
        std::fs::create_dir_all(&folder).unwrap();
        speak(&folder.join("voice-1.wav"), 4, 0.5);
        let mut desk = Desk::open(&folder);
        assert_eq!(desk.length(), 4 * SECOND);
        desk.cut(desk.time_of(12)..desk.time_of(24));
        assert_eq!(desk.waveform().len(), 36);

        // The app stopped while this was being said.
        speak(&folder.join("voice-2.wav"), 2, 0.25);
        let mut desk = Desk::open(&folder);
        assert_eq!(desk.length(), 5 * SECOND);
        let bars = desk.waveform();
        assert_eq!((bars[0], bars[59]), (0.5, 0.25));
        assert_eq!(Reader::open(&desk.preview().unwrap()).unwrap().frames(), 5 * 48_000);
        desk.undo();
        desk.undo();
        assert_eq!(desk.length(), 4 * SECOND);
        // Undone, but still known, so it is not added again.
        assert_eq!(Desk::open(&folder).length(), 4 * SECOND);
        std::fs::remove_dir_all(&folder).unwrap();
    }
}
