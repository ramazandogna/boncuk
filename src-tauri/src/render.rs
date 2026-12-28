//! A smaller copy with the choices of the person: how large it would be, and the work itself.

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use boncuk_core::library::Media;
use boncuk_core::phase::Kind;
use boncuk_core::queue::Work;
use boncuk_core::session::Progress;
use boncuk_host::render::{Choice, Guess, Plan, TOO_TIGHT};
use boncuk_host::system;

use crate::app::{App, tongue};

#[derive(Default)]
pub struct Desk {
    /// The last file that was looked at, so that the start does not measure it again.
    plan: Mutex<Option<(PathBuf, Choice, Plan)>>,
    /// Counts the questions. Only the newest one is worth an answer.
    asked: AtomicU64,
}

impl Desk {
    /// Measures one file at a time. `turn` is the question that this answers.
    fn plan(&self, path: &Path, choice: Choice, turn: Option<u64>) -> Result<Plan, String> {
        let mut known = self.plan.lock().unwrap_or_else(|e| e.into_inner());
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

    /// Puts the copy at the end of the queue.
    pub fn start_render(&self, path: PathBuf, choice: Choice) -> Result<(), String> {
        let name = self.library.describe(&path)?.name;
        self.enqueue(name, Work::Copy { file: path, choice });
        Ok(())
    }

    pub(crate) fn make_copy(self: &Arc<Self>, path: &Path, choice: Choice, progress: &Progress) -> Result<PathBuf, String> {
        let plan = self.render.plan(path, choice, None)?;
        let folder = self.open_folder(if Media::of(path) == Some(Media::Sound) { Kind::Voice } else { Kind::Screen })?;
        let drafts = self.data().join("render");
        for place in [&folder, &self.data().to_path_buf()] {
            if system::free_space(place).is_some_and(|free| free < plan.guess.bytes.saturating_mul(3) / 2 + SPARE) {
                return Err(NO_ROOM.into());
            }
        }
        let name = format!("{}, {}", path.file_stem().unwrap_or_default().to_string_lossy(), tongue(&self.settings()).small());
        plan.run(path, &drafts, &folder, &name, progress)
    }
}

/// The word of the pages for a problem.
pub fn word(problem: &str) -> &'static str {
    match problem {
        TOO_TIGHT => "renderTight",
        NO_ROOM => "renderNoRoom",
        _ => "renderFailed",
    }
}

const NO_ROOM: &str = "there is no room on the disk";
/// What the Mac itself should keep.
const SPARE: u64 = 500_000_000;
