//! The one who works through the queue. A recording joins it the moment it ends, and a
//! smaller copy when it is asked for. While something is recorded, the work waits.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Condvar, Mutex, MutexGuard};
use std::time::{Duration, Instant};

use boncuk_core::audio::Polish;
use boncuk_core::library::{free_path, move_file};
use boncuk_core::phase::Kind;
use boncuk_core::queue::{Job, Queue, STOPPED, State, Work};
use boncuk_core::session::{self, Progress};
use boncuk_host::{clipboard, media, system};
use serde::Serialize;
use serde_json::json;
use tauri::Emitter;

use crate::app::App;
use crate::library::{self, Entry};
use crate::render;
use crate::stage::on_stage;
use crate::voice::Desk;

/// How many finished ones the list keeps.
const DONE: usize = 5;
/// The part of a voice take's work that goes into the sound itself.
const SOUND: f64 = 0.85;

#[derive(Default)]
pub struct Line {
    inner: Mutex<Inner>,
    /// Rings when there may be something to do. Nobody looks at a clock in between.
    bell: Condvar,
    /// Boncuk ends now, and even a recording is left for the next start.
    ending: AtomicBool,
}

#[derive(Default)]
struct Inner {
    queue: Queue,
    /// The job in the hands of the worker. It may have been stopped or taken out since.
    current: Option<u64>,
    /// The count of the clipboard when a recording ended. What the person copied after
    /// that is not replaced.
    clipboard: HashMap<u64, isize>,
}

/// A job as the pages see it. The path of the raw recording is not their business.
#[derive(Serialize)]
pub struct JobView {
    id: u64,
    name: String,
    kind: &'static str,
    state: State,
}

/// The small message that hangs from the bead.
#[derive(Clone, Debug, Serialize)]
pub struct Hint {
    pub id: u64,
    pub name: &'static str,
    /// The finished file is on the clipboard.
    pub copied: bool,
}

impl Line {
    // A panic in one thread must not take the queue down with it.
    fn lock(&self) -> MutexGuard<'_, Inner> {
        self.inner.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// Wakes the worker. The lock makes sure that it does not fall asleep in between.
    pub fn ring(&self) {
        drop(self.lock());
        self.bell.notify_all();
    }

    pub fn view(&self) -> Vec<JobView> {
        let kind = |work: &Work| match work {
            Work::Screen { .. } => "screen",
            Work::Voice { .. } => "voice",
            Work::Copy { .. } => "copy",
        };
        let inner = self.lock();
        let line = |job: &Job| JobView { id: job.id, name: job.name.clone(), kind: kind(&job.work), state: job.state.clone() };
        inner.queue.jobs().iter().map(line).collect()
    }

    pub fn has_work(&self) -> bool {
        let inner = self.lock();
        inner.current.is_some() || inner.queue.has_work(false)
    }
}

impl App {
    /// Takes up what was left, and what a crash or a power cut left behind.
    pub fn start_queue(self: &Arc<Self>) {
        let left = Queue::load(&self.queue_file());
        self.line.lock().queue = left;
        let found = |root: &Path| {
            let mut folders: Vec<_> = std::fs::read_dir(root).into_iter().flatten().flatten().map(|e| e.path()).collect();
            folders.sort();
            folders
        };
        let screens = session::unfinished(&self.data().join("recordings")).into_iter().map(|f| (Kind::Screen, f));
        let voices = found(&self.data().join("queue")).into_iter().map(|f| (Kind::Voice, f));
        for (kind, folder) in screens.chain(voices) {
            let known = self.line.lock().queue.jobs().iter().any(|job| job.work.raw() == Some(&folder));
            if !known {
                self.enqueue(self.recording_name(kind), work(kind, folder, self.polish()));
                self.notice("recovered", "");
            }
        }
        let app = self.clone();
        std::thread::spawn(move || app.work());
        self.changed();
    }

    fn queue_file(&self) -> PathBuf {
        self.data().join("queue.json")
    }

    pub fn enqueue(&self, name: String, work: Work) -> u64 {
        let raw = work.raw().is_some();
        let id = self.with_queue(|inner| {
            let id = inner.queue.add(name, library::now(), work);
            if raw {
                inner.clipboard.insert(id, clipboard::count());
            }
            id
        });
        self.changed();
        id
    }

    /// Changes the queue, keeps it on the disk and wakes the worker.
    fn with_queue<T>(&self, change: impl FnOnce(&mut Inner) -> T) -> T {
        let mut inner = self.line.lock();
        let answer = change(&mut inner);
        if let Err(e) = inner.queue.save(&self.queue_file()) {
            // The recordings themselves are found again without the list.
            eprintln!("the queue was not saved: {e}");
        }
        drop(inner);
        self.line.bell.notify_all();
        answer
    }

    pub fn enqueue_recording(&self, kind: Kind, folder: PathBuf) -> u64 {
        self.enqueue(self.recording_name(kind), work(kind, folder, self.polish()))
    }

    // What the person can do

    pub fn stop_job(&self, id: u64) {
        self.with_queue(|inner| inner.queue.stop(id));
        self.changed();
    }

    pub fn resume_job(&self, id: u64) {
        self.with_queue(|inner| inner.queue.resume(id));
        self.changed();
    }

    pub fn move_job(&self, id: u64, to: usize) {
        self.with_queue(|inner| inner.queue.shift(id, to));
        self.changed();
    }

    /// Takes a job out. A recording that was not prepared yet goes to the Trash.
    pub fn remove_job(&self, id: u64) -> Result<(), String> {
        let (job, held) = self.with_queue(|inner| (inner.queue.remove(id), inner.current == Some(id)));
        self.changed();
        // The worker still reads its files, and throws them away when it has let go.
        match job {
            Some(job) if !held => self.throw_away(&job),
            _ => Ok(()),
        }
    }

    fn throw_away(&self, job: &Job) -> Result<(), String> {
        let done = matches!(job.state, State::Done { .. });
        if let Some(folder) = job.work.raw().filter(|folder| !done && folder.exists()) {
            system::move_to_trash(folder)?;
            self.sound("at", 1.0);
            self.notice("trashed", "");
        }
        Ok(())
    }

    pub fn tidy_queue(&self) {
        self.with_queue(|inner| inner.queue.tidy());
        self.changed();
    }

    /// Asks where a finished file should go. It is already safe in its folder.
    pub fn place_job(self: &Arc<Self>, id: u64) {
        let state = self.line.lock().queue.get(id).map(|job| job.state.clone());
        let Some(State::Done { file, was, bytes, seconds }) = state else { return };
        let to = self.place_file(file.clone());
        if to != file {
            self.with_queue(|inner| inner.queue.set(id, State::Done { file: to, was, bytes, seconds }));
            self.library_changed();
            self.changed();
        }
    }

    // The work

    fn work(self: &Arc<Self>) {
        loop {
            let job = {
                let mut inner = self.line.lock();
                loop {
                    let quitting = self.quitting.load(Ordering::Relaxed);
                    let free = !self.is_busy() && !self.line.ending.load(Ordering::Relaxed);
                    if let Some(job) = free.then(|| inner.queue.begin(quitting)).flatten() {
                        inner.current = Some(job.id);
                        break job;
                    }
                    inner = self.line.bell.wait(inner).unwrap_or_else(|e| e.into_inner());
                }
            };
            self.changed();
            let started = Instant::now();
            let made = self.make(&job);
            println!("{} took {:.2} s", job.name, started.elapsed().as_secs_f64());
            self.put_down(job, made);
        }
    }

    fn make(self: &Arc<Self>, job: &Job) -> Result<Entry, String> {
        let told = Mutex::new(Instant::now());
        let progress = |done: f64| {
            // A recording needs the encoder for itself, and must not lose a frame to this.
            while self.is_busy() && self.may_go_on(job) {
                std::thread::sleep(Duration::from_millis(200));
            }
            let mut told = told.lock().unwrap_or_else(|e| e.into_inner());
            if told.elapsed() > Duration::from_millis(100) {
                *told = Instant::now();
                self.line.lock().queue.progress(job.id, done);
                let _ = self.handle.emit("working", json!({ "id": job.id, "done": done }));
            }
            self.may_go_on(job)
        };
        let made = match &job.work {
            Work::Screen { folder, polish } => self.make_screen(folder, *polish, &job.name, &progress)?,
            Work::Voice { folder, polish } => self.make_voice(folder, *polish, &job.name, &progress)?,
            Work::Copy { file, choice } => self.make_copy(file, *choice, &progress)?,
        };
        if let Err(e) = system::mark(&made) {
            eprintln!("{} has no mark: {e}", made.display());
        }
        // The raw files are not deleted, so a mistake in here can be undone.
        if let Some(folder) = job.work.raw()
            && let Err(e) = system::move_to_trash(folder)
        {
            eprintln!("the raw recording stays in {}: {e}", folder.display());
            // Out of the way, so that the next start does not make it once more.
            let kept = self.data().join("kept");
            let _ = std::fs::create_dir_all(&kept);
            let _ = std::fs::rename(folder, kept.join(folder.file_name().unwrap_or_default()));
        }
        self.library.describe(&made)
    }

    fn may_go_on(&self, job: &Job) -> bool {
        // A recording is still finished when Boncuk is asked to end. A copy can wait.
        let ends =
            self.line.ending.load(Ordering::Relaxed) || (job.work.raw().is_none() && self.quitting.load(Ordering::Relaxed));
        !ends && matches!(self.line.lock().queue.get(job.id), Some(Job { state: State::Working { .. }, .. }))
    }

    fn make_screen(self: &Arc<Self>, folder: &Path, polish: Polish, name: &str, progress: &Progress) -> Result<PathBuf, String> {
        let out = free_path(&self.open_folder(Kind::Screen)?, name, "mp4");
        session::finish(folder, polish, &out, media::length, media::join, progress)?;
        Ok(out)
    }

    fn make_voice(self: &Arc<Self>, folder: &Path, polish: Polish, name: &str, progress: &Progress) -> Result<PathBuf, String> {
        let mix = Desk::open(folder).render(polish, "finished.wav", &|done| progress(done * SOUND))?;
        let draft = mix.with_extension("m4a");
        let _ = std::fs::remove_file(&draft);
        media::join(None, Some(&mix), &draft, &|done| progress(SOUND + done * (1.0 - SOUND)))?;
        let out = free_path(&self.open_folder(Kind::Voice)?, name, "m4a");
        move_file(&draft, &out)?;
        Ok(out)
    }

    /// Writes down how a job went, and tells the person.
    fn put_down(self: &Arc<Self>, job: Job, made: Result<Entry, String>) {
        let raw = job.work.raw().is_some();
        let stopped = matches!(&made, Err(e) if e.contains(STOPPED));
        if let Err(e) = &made
            && !stopped
        {
            eprintln!("{} was not made: {e}", job.name);
        }
        let state = match &made {
            Ok(entry) => {
                let was = match &job.work {
                    Work::Copy { file, .. } => std::fs::metadata(file).ok().map(|m| m.len()),
                    _ => None,
                };
                State::Done { file: entry.path.clone(), was, bytes: entry.bytes, seconds: entry.seconds }
            }
            Err(e) => State::Failed { word: if raw { "notFinished" } else { render::word(e) }.into() },
        };
        let (mut copied, mut known) = (false, false);
        let gone = self.with_queue(|inner| {
            inner.current = None;
            let before = inner.clipboard.remove(&job.id);
            known = raw && before.is_none();
            let gone = inner.queue.get(job.id).is_none();
            // A job that was stopped, or was running when Boncuk ends, keeps its state.
            if gone || stopped {
                return gone;
            }
            inner.queue.set(job.id, state);
            inner.queue.keep_done(DONE);
            if let (Ok(entry), Some(count)) = (&made, before)
                && clipboard::count() == count
            {
                copied = system::copy_file(&entry.path);
                // The next one may take the place of this one, but not of anything else.
                let now = clipboard::count();
                inner.clipboard.values_mut().filter(|c| **c == count).for_each(|c| *c = now);
            }
            gone
        });
        self.changed();
        if gone {
            // Taken out at the last moment. What was made goes the same way.
            let made = made.map_or(Ok(()), |entry| system::move_to_trash(&entry.path));
            if let Err(e) = made.and_then(|()| self.throw_away(&job)) {
                self.notice("failed", e);
            }
            return self.library_changed();
        }
        if stopped {
            return;
        }
        self.library_changed();
        if made.is_ok() {
            self.sound("bitti", 1.0);
        }
        // It failed before the last start too. The list shows it, and nobody is told again.
        if made.is_err() && known {
            return;
        }
        let name = if made.is_err() { "failed" } else { "ready" };
        self.show_hint(Hint { id: job.id, name, copied }, false);
    }

    /// Hangs a small message under the bead. `instead` puts it in the place of the panel.
    pub fn show_hint(&self, hint: Hint, instead: bool) {
        if self.is_busy() && !instead {
            return;
        }
        on_stage(&self.handle, move |stage| stage.show_hint(hint, instead));
        self.changed();
    }

    // The end

    /// Finishes the recordings that still wait. More than a few seconds nobody waits for:
    /// the rest is taken up at the next start.
    pub fn finish_queue(&self) {
        self.line.ring();
        let started = Instant::now();
        while started.elapsed() < Duration::from_secs(10) && self.line.lock().queue.has_work(true) {
            std::thread::sleep(Duration::from_millis(50));
        }
    }

    /// Boncuk ends. Waits a moment until the worker has let go of its files.
    pub fn close_queue(&self) {
        self.line.ending.store(true, Ordering::Relaxed);
        let started = Instant::now();
        while started.elapsed() < Duration::from_secs(3) && self.line.lock().current.is_some() {
            std::thread::sleep(Duration::from_millis(20));
        }
    }
}

fn work(kind: Kind, folder: PathBuf, polish: Polish) -> Work {
    match kind {
        Kind::Screen => Work::Screen { folder, polish },
        Kind::Voice => Work::Voice { folder, polish },
    }
}
