//! New versions of Boncuk itself.
//!
//! `latest.json` of the newest release on GitHub says what there is. Boncuk
//! installs it by itself while nobody is using it, and tells the person when it has to wait.
//! The site has the same file, for when GitHub does not answer. A download is installed only when it
//! was signed with our own key; `scripts/release.sh` makes both files.

use std::sync::Arc;
use std::sync::atomic::Ordering;
use std::time::Duration;

use boncuk_core::settings::write_atomically;
use boncuk_host::system;
use serde::Serialize;
use tauri::Emitter;
use tauri::async_runtime::block_on;
use tauri_plugin_updater::{Update, UpdaterExt};

use crate::app::{App, tongue};
use crate::library;

#[derive(Default)]
pub enum State {
    #[default]
    None,
    Ready(Box<Update>),
    /// How much of it has arrived, from 0 to 100.
    Loading(String, u64),
}

/// A version that could not be installed yet.
pub struct Waits {
    version: String,
    pub since: u64,
}

/// What the pages show.
#[derive(Clone, Debug, Serialize)]
pub struct View {
    version: String,
    loading: Option<u64>,
}

impl State {
    pub fn view(&self) -> Option<View> {
        match self {
            Self::None => None,
            Self::Ready(update) => Some(View { version: update.version.clone(), loading: None }),
            Self::Loading(version, done) => Some(View { version: version.clone(), loading: Some(*done) }),
        }
    }
}

impl App {
    /// Looks for a newer version, and keeps it for the pages and the menu. Returns
    /// whether there is one.
    pub fn look_for_update(self: &Arc<Self>) -> Result<bool, String> {
        if matches!(*self.update.lock().unwrap(), State::Loading(..)) {
            return Ok(true);
        }
        let builder = self.handle.updater_builder().timeout(Duration::from_secs(20));
        #[cfg(debug_assertions)]
        let builder = match std::env::var("BONCUK_UPDATES").ok().and_then(|link| link.parse().ok()) {
            Some(link) => builder.endpoints(vec![link]).map_err(|e| e.to_string())?,
            None => builder,
        };
        let updater = builder.build().map_err(|e| e.to_string())?;
        let found = block_on(updater.check()).map_err(|e| e.to_string())?;
        let is_new = found.is_some();
        // The next start knows it too, without asking the network again.
        let kept = self.data().join("update.json");
        let saved = match &found {
            Some(update) => serde_json::to_vec(&update.raw_json).map_err(Into::into).and_then(|d| write_atomically(&kept, &d)),
            None => {
                let _ = std::fs::remove_file(&kept);
                Ok(())
            }
        };
        if let Err(e) = saved {
            eprintln!("{} was not saved: {e}", kept.display());
        }
        *self.update.lock().unwrap() = found.map_or(State::None, |update| State::Ready(Box::new(update)));
        self.changed();
        Ok(is_new)
    }

    /// What the last look found, when this version is still older than that.
    pub fn remember_update(&self) {
        let known = std::fs::read(self.data().join("update.json")).ok().and_then(|d| serde_json::from_slice(&d).ok());
        let Some(known) = known else { return };
        if let Ok(Some(update)) = self.handle.updater_builder().build().and_then(|updater| updater.restore_update(known)) {
            *self.update.lock().unwrap() = State::Ready(Box::new(update));
            self.changed();
        }
    }

    /// Downloads the version that was found, puts it in the place of this one and opens
    /// it. A recording is never interrupted for it.
    pub fn install_update(self: &Arc<Self>) {
        if self.is_busy() || self.line.has_work() {
            return self.notice("updateBusy", "");
        }
        if !self.install(|| true) {
            self.notice("updateBusy", "");
        }
    }

    /// Installs a new version while nobody is using Boncuk. Returns whether one waits for that.
    pub fn update_by_itself(self: &Arc<Self>) -> bool {
        if !self.has_update() {
            return false;
        }
        // Somebody may start to use it during the download. Then it waits for the next time.
        let waits = !self.is_unused() || !self.install(|| self.is_unused());
        if waits {
            self.tell_waiting();
        }
        waits
    }

    /// Says once that a version waits. Pressing the notification opens the panel, which has
    /// a button for installing it at once.
    fn tell_waiting(&self) {
        let version = match &*self.update.lock().unwrap() {
            State::Ready(update) => update.version.clone(),
            _ => return,
        };
        {
            let mut waits = self.waits.lock().unwrap();
            if waits.as_ref().is_some_and(|w| w.version == version) {
                return;
            }
            *waits = Some(Waits { version: version.clone(), since: library::now() });
        }
        let text = tongue(&self.settings()).update_waits();
        system::notify(&format!("update-{version}"), &format!("Boncuk {version}"), text, None);
        eprintln!("Boncuk {version} waits until nobody uses this one");
    }

    /// Says once that this is a newer version than the last time.
    pub fn tell_updated(self: &Arc<Self>) {
        let settings = self.settings();
        let version = env!("CARGO_PKG_VERSION");
        if settings.last_version == version {
            return;
        }
        self.remember("lastVersion", version.into());
        // Somebody who has just met Boncuk was not updated.
        if settings.setup_seen {
            system::notify("updated", &format!("Boncuk {version}"), tongue(&settings).updated(), None);
        }
    }

    /// Returns `false` only when it was not the time for it any more.
    fn install(self: &Arc<Self>, still: impl Fn() -> bool) -> bool {
        let update = {
            let mut state = self.update.lock().unwrap();
            let State::Ready(update) = std::mem::take(&mut *state) else { return true };
            *state = State::Loading(update.version.clone(), 0);
            update
        };
        self.changed();
        // The time limit of the check would cut off a slow download.
        let mut slow = (*update).clone();
        slow.timeout = None;
        let (mut have, mut told) = (0, 0);
        let bytes = block_on(slow.download(
            |part, whole| {
                have += part as u64;
                let done = whole.map_or(0, |whole| have * 100 / whole.max(1)).min(100);
                if done >= told + 5 || (done == 100 && told < 100) {
                    told = done;
                    *self.update.lock().unwrap() = State::Loading(update.version.clone(), done);
                    self.changed();
                }
            },
            || {},
        ));
        let result = bytes.map_err(|e| e.to_string()).and_then(|bytes| {
            // Something may have been started while it was downloading. No recording can
            // start any more once this is set.
            if !still() || !self.close_for_update() {
                return Err(String::new());
            }
            slow.install(bytes).map_err(|e| e.to_string())
        });
        match result {
            Ok(()) => self.handle.restart(),
            Err(e) => {
                self.quitting.store(false, Ordering::Relaxed);
                *self.update.lock().unwrap() = State::Ready(update);
                self.changed();
                if e.is_empty() {
                    return false;
                }
                eprintln!("the update did not work: {e}");
                self.notice("updateFailed", "");
                true
            }
        }
    }

    pub fn has_update(&self) -> bool {
        matches!(*self.update.lock().unwrap(), State::Ready(_))
    }

    /// Asked for by hand: says so when there is nothing new.
    pub fn check_update_now(self: &Arc<Self>) -> &'static str {
        match self.look_for_update() {
            Ok(true) => "ready",
            Ok(false) => "none",
            Err(e) => {
                eprintln!("looking for an update: {e}");
                let _ = self.handle.emit("changed", ());
                "failed"
            }
        }
    }
}
