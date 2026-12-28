//! What waits to be prepared: recordings that have just ended, and smaller copies. One at
//! a time, the first one first, unless the person puts another in front.

use std::fs;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::Result;
use crate::audio::Polish;
use crate::choice::Choice;
use crate::settings::write_atomically;

/// What someone who was told to stop answers.
pub const STOPPED: &str = "stopped";

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", tag = "kind")]
pub enum Work {
    /// The folder of a screen recording that has ended.
    Screen {
        folder: PathBuf,
        polish: Polish,
    },
    /// The folder of a voice take that is done.
    Voice {
        folder: PathBuf,
        polish: Polish,
    },
    Copy {
        file: PathBuf,
        choice: Choice,
    },
}

impl Work {
    /// The raw recording. It is the only one that there is.
    pub fn raw(&self) -> Option<&Path> {
        match self {
            Self::Screen { folder, .. } | Self::Voice { folder, .. } => Some(folder),
            Self::Copy { .. } => None,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", tag = "name")]
pub enum State {
    Waiting,
    Working {
        done: f64,
    },
    /// By the person. It goes on when they say so, from the beginning.
    Stopped,
    Done {
        file: PathBuf,
        /// Bytes of the file that a copy was made from.
        was: Option<u64>,
        bytes: u64,
        seconds: f64,
    },
    /// The word that explains it.
    Failed {
        word: String,
    },
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Job {
    pub id: u64,
    pub name: String,
    /// Seconds since 1970.
    pub added: u64,
    pub work: Work,
    pub state: State,
}

#[derive(Debug, Default, Serialize, Deserialize)]
pub struct Queue {
    jobs: Vec<Job>,
    last: u64,
}

impl Queue {
    /// What was left at the last end. A job that was running then starts again.
    pub fn load(path: &Path) -> Self {
        let mut queue: Self = fs::read(path).ok().and_then(|d| serde_json::from_slice(&d).ok()).unwrap_or_default();
        for job in &mut queue.jobs {
            if !matches!(job.state, State::Stopped) {
                job.state = State::Waiting;
            }
        }
        // Its recording may have been put into the Trash by hand.
        queue.jobs.retain(|job| job.work.raw().is_none_or(Path::exists));
        queue
    }

    pub fn save(&self, path: &Path) -> Result<()> {
        let jobs = self.jobs.iter().filter(|job| !matches!(job.state, State::Done { .. })).cloned().collect();
        let left = serde_json::to_vec(&Self { jobs, last: self.last }).map_err(|e| e.to_string())?;
        write_atomically(path, &left).map_err(|e| e.to_string())
    }

    pub fn jobs(&self) -> &[Job] {
        &self.jobs
    }

    pub fn get(&self, id: u64) -> Option<&Job> {
        self.jobs.iter().find(|job| job.id == id)
    }

    pub fn add(&mut self, name: String, added: u64, work: Work) -> u64 {
        self.last += 1;
        self.jobs.push(Job { id: self.last, name, added, work, state: State::Waiting });
        self.last
    }

    /// The first one that waits, which works from now on. `only_raw` leaves the copies out.
    pub fn begin(&mut self, only_raw: bool) -> Option<Job> {
        let job = self.jobs.iter_mut().find(|j| j.state == State::Waiting && (!only_raw || j.work.raw().is_some()))?;
        job.state = State::Working { done: 0.0 };
        Some(job.clone())
    }

    pub fn set(&mut self, id: u64, state: State) {
        if let Some(job) = self.jobs.iter_mut().find(|job| job.id == id) {
            job.state = state;
        }
    }

    /// Only a job that still works gets further.
    pub fn progress(&mut self, id: u64, done: f64) {
        if matches!(self.get(id), Some(Job { state: State::Working { .. }, .. })) {
            self.set(id, State::Working { done });
        }
    }

    pub fn stop(&mut self, id: u64) {
        if self.get(id).is_some_and(|job| matches!(job.state, State::Waiting | State::Working { .. })) {
            self.set(id, State::Stopped);
        }
    }

    pub fn resume(&mut self, id: u64) {
        if self.get(id).is_some_and(|job| matches!(job.state, State::Stopped | State::Failed { .. })) {
            self.set(id, State::Waiting);
        }
    }

    /// Puts a job at another place in the list.
    pub fn shift(&mut self, id: u64, to: usize) {
        if let Some(at) = self.jobs.iter().position(|job| job.id == id) {
            let job = self.jobs.remove(at);
            self.jobs.insert(to.min(self.jobs.len()), job);
        }
    }

    pub fn remove(&mut self, id: u64) -> Option<Job> {
        let at = self.jobs.iter().position(|job| job.id == id)?;
        Some(self.jobs.remove(at))
    }

    /// Forgets what is done and was seen. The files stay.
    pub fn tidy(&mut self) {
        self.jobs.retain(|job| !matches!(job.state, State::Done { .. }));
    }

    /// Forgets the oldest finished ones when there are more than `most`.
    pub fn keep_done(&mut self, most: usize) {
        let done = |job: &Job| matches!(job.state, State::Done { .. });
        let mut extra = self.jobs.iter().filter(|job| done(job)).count().saturating_sub(most);
        self.jobs.retain(|job| {
            let goes = extra > 0 && done(job);
            extra -= usize::from(goes);
            !goes
        });
    }

    /// Something works, or will without being asked.
    pub fn has_work(&self, only_raw: bool) -> bool {
        self.jobs
            .iter()
            .filter(|job| !only_raw || job.work.raw().is_some())
            .any(|job| matches!(job.state, State::Waiting | State::Working { .. }))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::choice::{Codec, Goal, Sound};
    use crate::settings::{Loudness, Noise};

    fn copy() -> Work {
        let choice = Choice { goal: Goal::High, resolution: None, codec: Codec::H265, frames: None, sound: Sound::Same };
        Work::Copy { file: "a.mp4".into(), choice }
    }

    fn recording(folder: &Path) -> Work {
        let polish = Polish { noise: Noise::Off, loudness: Loudness::Untouched, soften_plosives: false };
        Work::Screen { folder: folder.into(), polish }
    }

    fn order(queue: &Queue) -> Vec<u64> {
        queue.jobs().iter().map(|job| job.id).collect()
    }

    #[test]
    fn the_first_one_in_is_the_first_one_out() {
        let mut queue = Queue::default();
        let all: Vec<_> = (0..3).map(|i| queue.add(i.to_string(), 0, copy())).collect();
        for id in &all {
            assert_eq!(queue.begin(false).unwrap().id, *id);
            queue.set(*id, State::Failed { word: String::new() });
        }
        assert!(queue.begin(false).is_none() && !queue.has_work(false));
    }

    #[test]
    fn jobs_can_be_stopped_moved_and_taken_out() {
        let mut queue = Queue::default();
        let [a, b, c] = ["a", "b", "c"].map(|name| queue.add(name.into(), 0, copy()));
        queue.shift(c, 0);
        assert_eq!(order(&queue), [c, a, b]);
        queue.stop(c);
        assert_eq!(queue.begin(false).unwrap().id, a);
        queue.stop(a);
        queue.resume(c);
        assert_eq!(queue.begin(false).unwrap().id, c);
        queue.remove(b);
        queue.shift(a, 99);
        assert_eq!(order(&queue), [c, a]);
    }

    #[test]
    fn a_recording_goes_before_copies_when_boncuk_ends() {
        let mut queue = Queue::default();
        queue.add("copy".into(), 0, copy());
        let recording = queue.add("recording".into(), 0, recording(Path::new("/")));
        assert!(queue.has_work(true));
        assert_eq!(queue.begin(true).unwrap().id, recording);
        assert!(queue.begin(true).is_none());
    }

    #[test]
    fn what_was_left_goes_on_after_a_restart() {
        let folder = std::env::temp_dir().join(format!("boncuk-queue-{}", std::process::id()));
        fs::create_dir_all(&folder).unwrap();
        let file = folder.join("queue.json");
        let mut queue = Queue::default();
        let running = queue.add("running".into(), 1, recording(&folder));
        let stopped = queue.add("stopped".into(), 2, copy());
        let done = queue.add("done".into(), 3, copy());
        queue.add("gone".into(), 4, recording(&folder.join("gone")));
        queue.begin(false);
        queue.stop(stopped);
        queue.set(done, State::Done { file: "b.mp4".into(), was: Some(9), bytes: 3, seconds: 1.0 });
        queue.save(&file).unwrap();
        let mut queue = Queue::load(&file);
        assert_eq!(order(&queue), [running, stopped]);
        assert_eq!(queue.get(running).unwrap().state, State::Waiting);
        assert_eq!(queue.get(stopped).unwrap().state, State::Stopped);
        // A number is never given twice.
        assert_eq!(queue.add("new".into(), 5, copy()), 5);
        fs::remove_dir_all(&folder).unwrap();
    }
}
