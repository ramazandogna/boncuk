//! The copy that is being written with the choices of the person. One at a time, and it
//! goes on when the panel is closed.

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use boncuk_core::library::Media;
use boncuk_core::phase::Kind;
use boncuk_host::render::{Choice, Guess, Plan, TOO_TIGHT};
use boncuk_host::system;
use serde::Serialize;
use tauri::Emitter;

use crate::app::{App, tongue};
use crate::library::Entry;

/// What the page shows. It stays until the person puts it away.
#[derive(Clone, Debug, Serialize)]
pub struct Job {
    source: Entry,
    state: State,
}

#[derive(Clone, Debug, Serialize)]
#[serde(tag = "name", rename_all = "camelCase")]
enum State {
    Working {
        done: f64,
    },
    Done {
        made: Box<Entry>,
    },
    /// The word that explains it.
    Failed {
        word: &'static str,
    },
}

#[derive(Default)]
pub struct Desk {
    job: Mutex<Option<Job>>,
    stop: AtomicBool,
    /// The last file that was looked at, so that the start does not measure it again.
    plan: Mutex<Option<(PathBuf, Choice, Plan)>>,
    /// Counts the questions. Only the newest one is worth an answer.
    asked: AtomicU64,
}

impl Desk {
    pub fn job(&self) -> Option<Job> {
        self.job.lock().unwrap().clone()
    }

    pub fn is_working(&self) -> bool {
        matches!(*self.job.lock().unwrap(), Some(Job { state: State::Working { .. }, .. }))
    }

    fn set(&self, next: State) {
        if let Some(job) = &mut *self.job.lock().unwrap() {
            job.state = next;
        }
    }

    /// Measures one file at a time. `turn` is the question that this answers.
    fn plan(&self, path: &Path, choice: Choice, turn: Option<u64>) -> Result<Plan, String> {
        let mut known = self.plan.lock().unwrap();
        // Somebody who tries the choices one after the other needs only the last answer.
        if turn.is_some_and(|turn| turn != self.asked.load(Ordering::Relaxed)) {
            return Err("asked again".into());
        }
        if let Some((file, chosen, plan)) = &*known
            && (file.as_path(), *chosen) == (path, choice)
        {
            return Ok(plan.clone());
        }
        let plan = Plan::make(path, &choice)?;
        *known = Some((path.into(), choice, plan.clone()));
        Ok(plan)
    }
}

impl App {
    pub fn guess_render(&self, path: &Path, choice: Choice) -> Result<Guess, String> {
        let turn = self.render.asked.fetch_add(1, Ordering::Relaxed) + 1;
        std::thread::sleep(Duration::from_millis(120));
        self.render.plan(path, choice, Some(turn)).map(|plan| plan.guess).map_err(|e| word(&e).into())
    }

    pub fn start_render(self: &Arc<Self>, path: PathBuf, choice: Choice) -> Result<(), String> {
        let source = self.library.describe(&path)?;
        {
            let mut job = self.render.job.lock().unwrap();
            if matches!(*job, Some(Job { state: State::Working { .. }, .. })) || self.quitting.load(Ordering::Relaxed) {
                return Err("a copy is being written".into());
            }
            self.render.stop.store(false, Ordering::Relaxed);
            *job = Some(Job { source, state: State::Working { done: 0.0 } });
        }
        self.changed();
        let app = self.clone();
        std::thread::spawn(move || {
            let made = app.write_render(&path, choice);
            if app.render.stop.load(Ordering::Relaxed) {
                *app.render.job.lock().unwrap() = None;
            } else {
                app.render.set(match made {
                    Ok(made) => State::Done { made: Box::new(made) },
                    Err(e) => {
                        eprintln!("{} was not rendered: {e}", path.display());
                        State::Failed { word: word(&e) }
                    }
                });
                app.sound("bitti", 1.0);
                app.library_changed();
            }
            app.changed();
        });
        Ok(())
    }

    fn write_render(self: &Arc<Self>, path: &Path, choice: Choice) -> Result<Entry, String> {
        let plan = self.render.plan(path, choice, None)?;
        let folder = self.open_folder(if Media::of(path) == Some(Media::Sound) { Kind::Voice } else { Kind::Screen })?;
        let drafts = self.data().join("render");
        for place in [&folder, &self.data().to_path_buf()] {
            if system::free_space(place).is_some_and(|free| free < plan.guess.bytes.saturating_mul(3) / 2 + SPARE) {
                return Err(NO_ROOM.into());
            }
        }
        let name = format!("{}, {}", path.file_stem().unwrap_or_default().to_string_lossy(), tongue(&self.settings()).small());
        let told = AtomicU64::new(0);
        let made = plan.run(path, &drafts, &folder, &name, |done| {
            // A recording needs the encoder for itself, and must not lose a frame to this.
            while self.is_busy() && !self.render.stop.load(Ordering::Relaxed) {
                std::thread::sleep(Duration::from_millis(200));
            }
            let steps = (done * 200.0) as u64;
            if told.swap(steps, Ordering::Relaxed) != steps && !self.render.stop.load(Ordering::Relaxed) {
                self.render.set(State::Working { done });
                let _ = self.handle.emit("rendering", done);
            }
            !self.render.stop.load(Ordering::Relaxed)
        })?;
        system::mark(&made)?;
        self.library.describe(&made)
    }

    /// Stops the copy, and waits until its draft is gone. A finished one is only put away.
    pub fn cancel_render(&self) {
        self.render.stop.store(true, Ordering::Relaxed);
        for _ in 0..100 {
            if !self.render.is_working() {
                break;
            }
            std::thread::sleep(Duration::from_millis(30));
        }
        let mut job = self.render.job.lock().unwrap();
        if !matches!(*job, Some(Job { state: State::Working { .. }, .. })) {
            *job = None;
        }
    }
}

/// The word of the pages for a problem.
fn word(problem: &str) -> &'static str {
    match problem {
        TOO_TIGHT => "renderTight",
        NO_ROOM => "renderNoRoom",
        _ => "renderFailed",
    }
}

const NO_ROOM: &str = "there is no room on the disk";
/// What the Mac itself should keep.
const SPARE: u64 = 500_000_000;
