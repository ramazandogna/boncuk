//! A screen recording while it is being made: one folder with the picture, the raw
//! sounds and a note of where each sound belongs.
//!
//! The folder is all that is needed to finish the recording, now or after a crash.

use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::mpsc::{self, Sender};
use std::thread::JoinHandle;

use crate::audio::{Clip, Polish, render};
use crate::settings::write_atomically;
use crate::wav::{Format, Reader, Writer};
use serde::{Deserialize, Serialize};

use crate::Result;
use crate::library::move_file;

/// Both systems write it so that a cut-off file can still be read.
pub const PICTURE: &str = if cfg!(windows) { "picture.mp4" } else { "picture.mov" };
const NOTE: &str = "session.json";
/// A sound this far from its place starts a new file at the right place.
const DRIFT: f64 = 0.03;
/// The part of the work that goes into the sound. The picture is only copied.
const SOUND: f64 = 0.8;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Track {
    Microphone,
    Mac,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
struct Piece {
    track: Track,
    file: String,
    /// Microseconds from the start of the recording.
    at: u64,
}

#[derive(Debug, Default, Serialize, Deserialize)]
struct Note {
    pieces: Vec<Piece>,
}

enum Message {
    Sound(Track, Format, f64, Vec<f32>),
    End(Track),
}

/// Writes every sound from one thread, so capture never waits for the disk.
pub struct Sounds {
    sender: Option<Sender<Message>>,
    disk: Option<JoinHandle<std::io::Result<()>>>,
}

#[derive(Clone)]
pub struct SoundInput(Sender<Message>);

impl SoundInput {
    /// `place` is in seconds from the start of the recording.
    pub fn add(&self, track: Track, format: Format, place: f64, samples: Vec<f32>) {
        let _ = self.0.send(Message::Sound(track, format, place, samples));
    }

    /// The next sound of this track starts a new file.
    pub fn end(&self, track: Track) {
        let _ = self.0.send(Message::End(track));
    }
}

impl Sounds {
    pub fn create(folder: &Path, on_error: impl Fn(String) + Send + 'static) -> Result<Self> {
        let folder = folder.to_path_buf();
        save_note(&folder, &Note::default()).map_err(|e| e.to_string())?;
        let (sender, messages) = mpsc::channel();
        let disk = std::thread::spawn(move || {
            let result = write_all(&folder, messages);
            if let Err(error) = &result {
                on_error(error.to_string());
            }
            result
        });
        Ok(Self { sender: Some(sender), disk: Some(disk) })
    }

    pub fn input(&self) -> SoundInput {
        SoundInput(self.sender.clone().expect("open"))
    }

    /// Waits for the last sound. Every `SoundInput` must be gone by now.
    pub fn finish(mut self) -> Result<()> {
        self.sender.take();
        let disk = self.disk.take().expect("finished once");
        disk.join().map_err(|_| "the disk thread failed")?.map_err(|e| e.to_string())
    }
}

fn write_all(folder: &Path, messages: mpsc::Receiver<Message>) -> std::io::Result<()> {
    let mut note = Note::default();
    let mut open: HashMap<Track, (Writer, Format, f64)> = HashMap::new();
    for message in messages {
        match message {
            Message::End(track) => {
                if let Some((writer, ..)) = open.remove(&track) {
                    writer.finish()?;
                }
            }
            Message::Sound(track, format, place, samples) => {
                let fits = open.get(&track).is_some_and(|(writer, f, start)| {
                    *f == format && (start + writer.frames() as f64 / f.rate as f64 - place).abs() < DRIFT
                });
                if !fits {
                    if let Some((writer, ..)) = open.remove(&track) {
                        writer.finish()?;
                    }
                    let file = format!("sound-{}.wav", note.pieces.len() + 1);
                    let writer = Writer::create(&folder.join(&file), format)?;
                    note.pieces.push(Piece { track, file, at: (place * 1e6) as u64 });
                    save_note(folder, &note)?;
                    open.insert(track, (writer, format, place));
                }
                open.get_mut(&track).expect("just opened").0.write(&samples)?;
            }
        }
    }
    open.into_values().try_for_each(|(writer, ..)| writer.finish().map(drop))
}

fn save_note(folder: &Path, note: &Note) -> std::io::Result<()> {
    write_atomically(&folder.join(NOTE), &serde_json::to_vec(note)?)
}

/// How much is done, from 0 to 1. The answer `false` stops the work.
pub type Progress<'a> = dyn Fn(f64) -> bool + Sync + 'a;

/// Makes the finished file. The folder is only read, apart from scratch files.
/// `length_of` tells the seconds of a file, and `join` puts picture and sound into one.
pub fn finish(
    folder: &Path,
    polish: Polish,
    out: &Path,
    length_of: impl Fn(&Path) -> Result<f64>,
    join: impl Fn(Option<&Path>, Option<&Path>, &Path, &Progress) -> Result<()>,
    progress: &Progress,
) -> Result<()> {
    let picture = folder.join(PICTURE);
    let length = length_of(&picture)?;
    if length <= 0.0 {
        return Err("nothing was recorded".into());
    }
    let note = fs::read(folder.join(NOTE)).map_err(|e| e.to_string())?;
    let note: Note = serde_json::from_slice(&note).map_err(|e| e.to_string())?;
    let length = (length * 1e6) as u64;
    let voice = clips(folder, &note, Track::Microphone, length);
    let mac = clips(folder, &note, Track::Mac, length);

    let mix = (!voice.is_empty() || !mac.is_empty()).then(|| folder.join("mix.wav"));
    if let Some(mix) = &mix {
        let _ = fs::remove_file(mix);
        render(&voice, &mac, length, polish, mix, &|done| progress(done * SOUND)).map_err(|e| e.to_string())?;
    }
    let draft = folder.join("finished.mp4");
    let _ = fs::remove_file(&draft);
    let before = if mix.is_some() { SOUND } else { 0.0 };
    join(Some(&picture), mix.as_deref(), &draft, &|done| progress(before + done * (1.0 - before)))?;
    let made = length_of(&draft)?;
    if (made - length as f64 / 1e6).abs() > 0.5 {
        return Err(format!("the finished file is {:.1} s instead of {:.1} s", made, length as f64 / 1e6));
    }
    move_file(&draft, out)?;
    if let Some(mix) = mix {
        let _ = fs::remove_file(mix);
    }
    Ok(())
}

/// The pieces of a track that can be read, cut where the next one starts.
fn clips(folder: &Path, note: &Note, track: Track, total: u64) -> Vec<Clip> {
    let mut clips: Vec<Clip> = note
        .pieces
        .iter()
        .filter(|p| p.track == track && p.at < total)
        .filter_map(|p| {
            let file = folder.join(&p.file);
            let reader = Reader::open(&file).ok()?;
            let length = reader.frames() * 1_000_000 / reader.format().rate as u64;
            (length > 0).then_some(Clip { file, start: 0, length: length.min(total - p.at), at: p.at })
        })
        .collect();
    clips.sort_by_key(|c| c.at);
    for i in 1..clips.len() {
        clips[i - 1].length = clips[i - 1].length.min(clips[i].at - clips[i - 1].at);
    }
    clips
}

/// Recordings that were being made when Boncuk or the Mac stopped.
pub fn unfinished(root: &Path) -> Vec<PathBuf> {
    let Ok(entries) = fs::read_dir(root) else { return Vec::new() };
    let mut folders: Vec<_> = entries.flatten().map(|e| e.path()).filter(|p| p.join(PICTURE).exists()).collect();
    folders.sort();
    folders
}

#[cfg(test)]
mod tests {
    use super::*;

    const MONO: Format = Format { rate: 1000, channels: 1 };

    #[test]
    fn sounds_go_where_they_belong() {
        let folder = std::env::temp_dir().join(format!("boncuk-session-{}", std::process::id()));
        fs::create_dir_all(&folder).unwrap();
        let sounds = Sounds::create(&folder, |e| panic!("{e}")).unwrap();
        let input = sounds.input();
        input.add(Track::Microphone, MONO, 0.5, vec![0.1; 1000]);
        input.add(Track::Mac, MONO, 0.0, vec![0.2; 500]);
        // A little early, as clocks do: the same file goes on.
        input.add(Track::Microphone, MONO, 1.49, vec![0.1; 1000]);
        // Switched off and on again.
        input.end(Track::Microphone);
        input.add(Track::Microphone, MONO, 4.0, vec![0.1; 1000]);
        // A gap without a switch, from a sound device that stopped for a moment.
        input.add(Track::Microphone, MONO, 6.0, vec![0.1; 1000]);
        drop(input);
        sounds.finish().unwrap();

        let note: Note = serde_json::from_slice(&fs::read(folder.join(NOTE)).unwrap()).unwrap();
        let places = |track| clips(&folder, &note, track, 6_500_000).iter().map(|c| (c.at, c.length)).collect::<Vec<_>>();
        assert_eq!(places(Track::Microphone), [(500_000, 2_000_000), (4_000_000, 1_000_000), (6_000_000, 500_000)]);
        assert_eq!(places(Track::Mac), [(0, 500_000)]);
        fs::remove_dir_all(&folder).unwrap();
    }
}
