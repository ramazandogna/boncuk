//! What happens when: the phases, the recordings and everything the pages see.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicIsize, AtomicU64, Ordering};
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::{Duration, Instant};

use boncuk_core::audio::Polish;
use boncuk_core::clips::{Clip, Clips, Copied, What};
use boncuk_core::library::{Media, free_path, move_file};
use boncuk_core::news::{self, News};
use boncuk_core::phase::{Action, Kind, Phase};
use boncuk_core::settings::{Area, Language, Settings, write_atomically};
use boncuk_core::take::SECOND;
use boncuk_core::words::Tongue;
use boncuk_host::capture::{Options, Recording, Target};
use boncuk_host::clipboard;
use boncuk_host::drag::Load;
use boncuk_host::microphone::{self, Device, Microphone};
use boncuk_host::overlay::Which;
use boncuk_host::picker::{Picker, window_frame};
use boncuk_host::playback::Playback;
use boncuk_host::shrink::Plan;
use boncuk_host::system::{self, Grant, Permission};
use boncuk_host::view::Desk as Display;
use boncuk_host::voice::Voice;
use boncuk_host::watch::{self, Whose};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use tauri::plugin::TauriPlugin;
use tauri::{AppHandle, Emitter, Manager, WebviewUrl, WebviewWindowBuilder, Wry};
use tauri_plugin_global_shortcut::{GlobalShortcutExt, Shortcut, ShortcutState};

use crate::library::{self, Library};
use crate::queue::{Hint, JobView, Line};
use crate::render;
use crate::stage::{Stage, ask_person, ask_stage, on_stage};
use crate::update;
use crate::voice::{Desk, Speaking};

/// Below this a recording is stopped while there is still room to finish it.
const DISK_STOP: u64 = 1_000_000_000;
const DISK_WARN: u64 = 5_000_000_000;
const DAY: u64 = 24 * 3600;
/// Between two looks for a new version. A look is one small file.
const LOOK: u64 = 4 * 3600;
/// How far one press goes back in a voice take.
const BACK: u64 = 10 * SECOND;
const VERSION: &str = env!("CARGO_PKG_VERSION");
const NEWS: &str = "https://raw.githubusercontent.com/ramazandogna/boncuk/main/announcements.json";

/// Files that arrived before the app was ready for them.
static EARLY: Mutex<Vec<PathBuf>> = Mutex::new(Vec::new());

pub struct App {
    pub handle: AppHandle,
    pub library: Library,
    data: PathBuf,
    documents: PathBuf,
    /// Where recordings went before. Used when Documents is closed to us.
    movies: PathBuf,
    inner: Mutex<Inner>,
    /// macOS is asking for a permission. Its window is not ours.
    asking: AtomicBool,
    /// The person is in System Settings for a permission.
    aside: AtomicBool,
    /// When a question of the system was answered. The app that was in front before comes
    /// back then, and that is not the person going elsewhere.
    pub(crate) answered: Mutex<Option<Instant>>,
    /// Ending, or making room for a new version. Nothing can be started any more.
    pub(crate) quitting: AtomicBool,
    pub(crate) update: Mutex<update::State>,
    /// When somebody last looked for a new version. Every start looks.
    looked: AtomicU64,
    pub(crate) waits: Mutex<Option<update::Waits>>,
    pub(crate) render: render::Desk,
    pub(crate) line: Line,
    /// The panel waits for a file from Finder, so a click there does not close it.
    pub(crate) awaits_file: AtomicBool,
    clips: Mutex<Clips>,
    /// The count of the clipboard after Boncuk itself wrote to it.
    own_copy: AtomicIsize,
}

struct Inner {
    settings: Settings,
    phase: Phase,
    /// Counts the starts, so that an old countdown cannot start a newer recording.
    attempt: u64,
    recording: Option<Recording>,
    session: PathBuf,
    voice: Desk,
    speaking: Option<Speaking>,
    meter: Option<Microphone>,
    playback: Option<Playback>,
    /// A picture was chosen this session or before.
    has_picture: bool,
    /// What the panel should do as soon as its page is ready.
    waiting: Option<&'static str>,
    /// Where the settings window opens.
    section: Option<Section>,
    disk_warned: bool,
    watches_clipboard: bool,
    open_files: HashMap<String, PathBuf>,
    plans: HashMap<PathBuf, Plan>,
}

#[derive(Serialize)]
pub struct ClipList {
    clips: Vec<ClipLine>,
    /// macOS keeps the clipboard from Boncuk.
    denied: bool,
}

#[derive(Serialize)]
struct ClipLine {
    id: u64,
    #[serde(flatten)]
    what: What,
    path: Option<PathBuf>,
}

/// A page of the settings that a tab of the panel leads to.
#[derive(Clone, Copy, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Section {
    General,
    About,
    ScreenSettings,
    VoiceSettings,
    Clipboard,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Snapshot {
    settings: Settings,
    tongue: &'static str,
    phase: Phase,
    seconds: f64,
    voice: Option<VoiceView>,
    microphone: Option<Device>,
    /// H.265 can be written here.
    h265: bool,
    fast_display: bool,
    notch: bool,
    captions: bool,
    version: String,
    waiting: Option<&'static str>,
    update: Option<update::View>,
    queue: Vec<JobView>,
    /// The panel is only a small message under the bead.
    hint: Option<Hint>,
    /// Sound and video open in Boncuk when they are double-clicked.
    is_default: bool,
    /// Pictures do too.
    opens_pictures: bool,
    /// The newest announcement, until it was read or put away.
    news: Option<News>,
    /// There is a page where people can buy a coffee.
    coffee: bool,
    permissions: Permissions,
    /// Some permission is missing, and the page with all of them was not shown yet.
    asks_permits: bool,
    folders: Folders,
}

#[derive(Serialize)]
struct Permissions {
    screen: Grant,
    microphone: Grant,
    camera: Grant,
    documents: Grant,
    notifications: Grant,
    paste: Grant,
    shots: Grant,
}

impl Permissions {
    fn complete(&self) -> bool {
        [self.screen, self.microphone, self.camera, self.documents, self.notifications, self.paste, self.shots]
            .iter()
            .all(|grant| *grant == Grant::Granted)
    }
}

#[derive(Serialize)]
struct Folders {
    voice: String,
    screen: String,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct VoiceView {
    bars: Vec<f32>,
    can_undo: bool,
}

pub fn tongue(settings: &Settings) -> Tongue {
    match settings.language {
        Language::System => Tongue::of(&system::language()),
        Language::Tr => Tongue::Tr,
        Language::En => Tongue::En,
        Language::De => Tongue::De,
        Language::Es => Tongue::Es,
        Language::Fr => Tongue::Fr,
        Language::Pt => Tongue::Pt,
        Language::Ru => Tongue::Ru,
        Language::Ar => Tongue::Ar,
        Language::Hi => Tongue::Hi,
        Language::Zh => Tongue::Zh,
        Language::Ja => Tongue::Ja,
        Language::Ko => Tongue::Ko,
    }
}

/// Where settings and unfinished work live, and where finished recordings go.
/// Our own data, the folder in Documents, and the one in Movies that came before it.
fn folders(handle: &AppHandle) -> Result<[PathBuf; 3], String> {
    #[cfg(all(debug_assertions, target_os = "macos"))]
    if let Some(folder) = crate::trial::folder() {
        return Ok(["data", "documents", "movies"].map(|name| folder.join(name)));
    }
    let path = handle.path();
    let data = path.app_data_dir().map_err(|e| e.to_string())?;
    let documents = path.document_dir().map_err(|e| e.to_string())?;
    let movies = path.video_dir().map_err(|e| e.to_string())?;
    Ok([data, documents, movies.join("Boncuk")])
}

/// The files among the words that the app was started with.
#[cfg(windows)]
pub fn files_in(words: impl Iterator<Item = String>) -> Vec<PathBuf> {
    words.map(PathBuf::from).filter(|path| path.is_file()).collect()
}

pub fn shortcuts() -> TauriPlugin<Wry> {
    tauri_plugin_global_shortcut::Builder::new()
        .with_handler(|handle, shortcut, event| {
            if event.state != ShortcutState::Pressed {
                return;
            }
            let app = App::of(handle);
            let settings = app.settings();
            let is = |keys: &str| keys.parse::<Shortcut>().is_ok_and(|s| s == *shortcut);
            if is(&settings.open_shortcut) {
                app.toggle_panel()
            } else if is(&settings.clipboard_shortcut) {
                app.open_clipboard()
            } else {
                app.record_from_anywhere()
            }
        })
        .build()
}

impl App {
    pub fn of(handle: &AppHandle) -> Arc<Self> {
        handle.state::<Arc<Self>>().inner().clone()
    }

    pub fn start(tauri: &mut tauri::App) -> Result<(), String> {
        #[cfg(target_os = "macos")]
        tauri.set_activation_policy(tauri::ActivationPolicy::Accessory);
        let handle = tauri.handle().clone();
        let [data, documents, movies] = folders(&handle)?;
        let settings = Settings::load(&data.join("settings.json"));
        let voice = Desk::open(&data.join("voice"));
        let app = Arc::new(Self {
            handle: handle.clone(),
            library: Library::default(),
            documents,
            movies,
            inner: Mutex::new(Inner {
                settings: settings.clone(),
                phase: Phase::Idle,
                attempt: 0,
                recording: None,
                session: PathBuf::new(),
                voice,
                speaking: None,
                meter: None,
                playback: None,
                has_picture: false,
                waiting: None,
                section: None,
                disk_warned: false,
                watches_clipboard: false,
                open_files: HashMap::new(),
                plans: HashMap::new(),
            }),
            clips: Mutex::new(Clips::open(&data.join("clipboard"))),
            data,
            asking: AtomicBool::new(false),
            aside: AtomicBool::new(false),
            answered: Mutex::default(),
            quitting: AtomicBool::new(false),
            update: Mutex::default(),
            looked: AtomicU64::new(0),
            waits: Mutex::default(),
            render: render::Desk::default(),
            line: Line::default(),
            awaits_file: AtomicBool::new(false),
            own_copy: AtomicIsize::new(-1),
        });
        tauri.manage(app.clone());
        Stage::build(&handle, &settings)?;
        let answers = app.clone();
        system::answer_notes(move || answers.open_from_icon());
        // macOS tells about files with an event, Windows on the command line.
        #[cfg(windows)]
        Self::open_files(&handle, files_in(std::env::args().skip(1)));
        // Files that Boncuk was opened with come before it is ready.
        let early = std::mem::take(&mut *EARLY.lock().unwrap());
        if let Some(path) = early.into_iter().next() {
            let app = app.clone();
            std::thread::spawn(move || app.open_player(path));
        }
        if let Err(e) = app.register_shortcuts() {
            app.notice("shortcutTaken", e);
        }
        app.watch_clipboard();
        std::thread::spawn({
            let app = app.clone();
            move || {
                app.tell_updated();
                app.remember_update();
                app.start_queue();
                loop {
                    app.daily();
                    app.count();
                    let waits = app.update_by_itself();
                    std::thread::sleep(Duration::from_secs(if waits { 600 } else { LOOK }));
                }
            }
        });
        #[cfg(all(debug_assertions, target_os = "macos"))]
        crate::trial::start(&app);
        if !settings.story_seen || app.asks_setup() {
            app.toggle_panel();
        } else {
            // Looking at the permissions can wait for macOS.
            let app = app.clone();
            std::thread::spawn(move || {
                if app.asks_permits(&app.permissions()) {
                    app.toggle_panel();
                }
            });
        }
        Ok(())
    }

    fn lock(&self) -> MutexGuard<'_, Inner> {
        // A panic in one thread must not take the recording down with it.
        self.inner.lock().unwrap_or_else(|e| e.into_inner())
    }

    pub fn settings(&self) -> Settings {
        self.lock().settings.clone()
    }

    /// Where a kind of recording goes.
    pub fn folder(&self, kind: Kind) -> PathBuf {
        let settings = self.settings();
        let (chosen, name) = match kind {
            Kind::Voice => (settings.voice_folder, "Voice"),
            Kind::Screen => (settings.screen_folder, "Screen Records"),
        };
        chosen.unwrap_or_else(|| self.documents.join("Boncuk").join(name))
    }

    /// The same, made and tried. The first time macOS asks for the Documents folder,
    /// so this runs before anything is recorded. A recording is never lost: when the
    /// folder is closed to us, the one in Movies takes it.
    pub fn open_folder(self: &Arc<Self>, kind: Kind) -> Result<PathBuf, String> {
        let folder = self.folder(kind);
        let first = folder.starts_with(&self.documents) && !self.documents_asked();
        if first {
            self.step_aside(true);
            self.asking.store(true, Ordering::Relaxed);
        }
        let made = std::fs::create_dir_all(&folder).and_then(|()| std::fs::read_dir(&folder).map(drop));
        if first {
            self.asking.store(false, Ordering::Relaxed);
            self.step_aside(false);
            self.remember("documentsAsked", true.into());
        }
        if made.is_ok() {
            return Ok(folder);
        }
        self.notice("folderClosed", "");
        std::fs::create_dir_all(&self.movies).map_err(|e| e.to_string())?;
        Ok(self.movies.clone())
    }

    /// Our own folders. Only these are cleaned up after a while. Documents is left out
    /// until macOS was asked, because looking into it would make macOS ask.
    fn own_folders(&self) -> Vec<PathBuf> {
        let asked = self.documents_asked();
        let mut all = vec![self.folder(Kind::Screen), self.folder(Kind::Voice), self.movies.clone()];
        all.retain(|f| asked || !f.starts_with(&self.documents));
        all.dedup();
        all
    }

    /// Everywhere a recording may be.
    pub fn all_folders(&self) -> Vec<PathBuf> {
        let mut all = self.own_folders();
        for place in self.settings().places {
            if !all.contains(&place) {
                all.push(place);
            }
        }
        all
    }

    /// Windows has no question about this folder.
    fn documents_asked(&self) -> bool {
        cfg!(windows) || self.settings().documents_asked
    }

    fn documents_state(&self) -> Grant {
        let inside = [Kind::Screen, Kind::Voice].iter().any(|k| self.folder(*k).starts_with(&self.documents));
        if !inside {
            Grant::Granted
        } else if !self.documents_asked() {
            Grant::Unasked
        } else if std::fs::read_dir(&self.documents).is_ok() {
            Grant::Granted
        } else {
            Grant::Denied
        }
    }

    fn permissions(&self) -> Permissions {
        let paste = match Permission::Paste.state() {
            // macOS shows its question once.
            Grant::Unasked if self.settings().paste_asked => Grant::Denied,
            state => state,
        };
        Permissions {
            screen: Permission::Screen.state(),
            microphone: Permission::Microphone.state(),
            camera: Permission::Camera.state(),
            documents: self.documents_state(),
            notifications: Permission::Notifications.state(),
            paste,
            shots: self.shots_state(),
        }
    }

    fn asks_permits(&self, permissions: &Permissions) -> bool {
        cfg!(target_os = "macos") && !self.settings().permits_seen && !permissions.complete()
    }

    /// Where macOS keeps the pictures of the screen.
    #[cfg(target_os = "macos")]
    pub fn shots_folder(&self) -> Option<PathBuf> {
        #[cfg(debug_assertions)]
        if let Some(trial) = crate::trial::folder() {
            return Some(trial.join("shots"));
        }
        boncuk_host::screenshots::folder()
    }

    /// Windows copies its pictures of the screen by itself.
    #[cfg(windows)]
    pub fn shots_folder(&self) -> Option<PathBuf> {
        None
    }

    fn shots_state(&self) -> Grant {
        match self.shots_folder() {
            None => Grant::Granted,
            Some(_) if !self.settings().shots_asked => Grant::Unasked,
            Some(folder) if std::fs::read_dir(&folder).is_ok() => Grant::Granted,
            Some(_) => Grant::Denied,
        }
    }

    /// The folder with the pictures of the screen, from the page with the permissions.
    pub fn permit_shots(self: &Arc<Self>) {
        self.step_aside(true);
        if self.shots_state() == Grant::Denied {
            return system::open_folder_settings();
        }
        self.asking.store(true, Ordering::Relaxed);
        // macOS asks at the first look, and this waits for the answer.
        let granted = self.shots_folder().is_none_or(|folder| std::fs::read_dir(folder).is_ok());
        self.asking.store(false, Ordering::Relaxed);
        *self.answered.lock().unwrap() = Some(Instant::now());
        if granted {
            self.step_aside(false);
        }
        self.remember("shotsAsked", true.into());
        self.changed();
    }

    /// The Documents folder, from the page with the permissions.
    pub fn permit_documents(self: &Arc<Self>) -> Result<(), String> {
        if self.documents_state() == Grant::Denied {
            self.step_aside(true);
            system::open_folder_settings();
            return Ok(());
        }
        self.open_folder(Kind::Voice)?;
        self.open_folder(Kind::Screen)?;
        self.changed();
        Ok(())
    }

    pub fn choose_folder(self: &Arc<Self>, kind: Kind) -> Result<(), String> {
        let (now, tongue) = (self.folder(kind), tongue(&self.settings()));
        let Some(folder) = ask_person(&self.handle, move |stage, reply| stage.choose_folder(&now, tongue, reply)) else {
            return Ok(());
        };
        // What is in the old folder stays in the library.
        self.know_place(self.folder(kind));
        self.set(if kind == Kind::Voice { "voiceFolder" } else { "screenFolder" }, json!(folder))
    }

    fn know_place(self: &Arc<Self>, place: PathBuf) {
        let mut places = self.settings().places;
        if !places.contains(&place) {
            places.push(place);
            self.remember("places", json!(places));
        }
    }

    /// Asks where a finished recording should go. It is already safe in its folder.
    pub(crate) fn place_file(self: &Arc<Self>, path: PathBuf) -> PathBuf {
        let (file, tongue) = (path.clone(), tongue(&self.settings()));
        let Some(to) = ask_person(&self.handle, move |stage, reply| stage.choose_place(&file, tongue, reply)) else {
            return path;
        };
        if to == path {
            return path;
        }
        // macOS has asked before it lets anyone choose a name that is taken.
        let moved = if to.exists() { system::move_to_trash(&to) } else { Ok(()) }
            .and_then(|()| move_file(&path, &to))
            .and_then(|()| system::mark(&to));
        if let Err(e) = moved {
            self.notice("failed", e);
            return if path.exists() { path } else { to };
        }
        if let Some(folder) = to.parent().filter(|f| !self.all_folders().iter().any(|known| known == f)) {
            self.know_place(folder.into());
        }
        to
    }

    /// Lets the windows of macOS come in front of the panel.
    fn step_aside(&self, aside: bool) {
        self.aside.store(aside, Ordering::Relaxed);
        on_stage(&self.handle, move |stage| stage.yield_front(aside));
    }

    /// Finishes what is being recorded, and ends.
    pub fn quit(self: &Arc<Self>) {
        self.quitting.store(true, Ordering::Relaxed);
        self.stop();
        self.finish_queue();
        self.handle.exit(0);
    }

    pub fn is_busy(&self) -> bool {
        self.lock().phase.is_busy()
    }

    /// Lets nothing start any more. `false` when something is being recorded.
    pub fn close_for_update(&self) -> bool {
        let works = self.line.has_work();
        let inner = self.lock();
        let free = !inner.phase.is_busy() && !works;
        self.quitting.store(free, Ordering::Relaxed);
        free
    }

    /// Nobody would notice if Boncuk was gone for a moment, and nothing would be lost.
    /// A voice take is on the disk and opens again. A window that was forgotten open counts
    /// only while it is in front, once a version has waited for a day.
    pub fn is_unused(&self) -> bool {
        let patient = self.waits.lock().unwrap().as_ref().is_none_or(|w| library::now().saturating_sub(w.since) < DAY);
        let inner = self.lock();
        let nothing = !inner.phase.is_busy() && inner.settings.setup_seen;
        drop(inner);
        let windows = self.handle.webview_windows();
        let shown = windows
            .values()
            .any(|w| w.label() != "panel" && w.is_visible().unwrap_or(true) && (patient || w.is_focused().unwrap_or(true)));
        nothing && !shown && !self.line.has_work() && !self.is_open()
    }

    pub fn is_open(&self) -> bool {
        ask_stage(&self.handle, |stage| stage.is_open()) == Some(true)
    }

    pub fn data(&self) -> &Path {
        &self.data
    }

    // What the pages see

    pub fn snapshot(&self) -> Snapshot {
        let (desk, hint) = ask_stage(&self.handle, |s| (s.desk(), s.hint())).unzip();
        // These look at the settings or wait for macOS, so they come before the lock.
        let (news, permissions) = (self.unread(), self.permissions());
        let asks_permits = self.asks_permits(&permissions);
        let home = self.documents.parent().unwrap_or(&self.documents);
        let short = |kind| {
            let folder = self.folder(kind);
            folder.strip_prefix(home).map_or_else(|_| folder.display().to_string(), |rest| format!("~/{}", rest.display()))
        };
        let folders = Folders { voice: short(Kind::Voice), screen: short(Kind::Screen) };
        // The worker asks for our lock while it holds the queue, never the other way round.
        let queue = self.line.view();
        let mut inner = self.lock();
        let microphone = microphone::current(inner.settings.microphone.as_deref());
        Snapshot {
            tongue: tongue(&inner.settings).code(),
            settings: inner.settings.clone(),
            phase: inner.phase,
            seconds: inner.recording.as_ref().map_or(0.0, Recording::length),
            voice: (inner.voice.exists() || inner.speaking.is_some())
                .then(|| VoiceView { bars: inner.voice.waveform(), can_undo: inner.voice.can_undo() }),
            microphone,
            h265: boncuk_host::render::has_h265(),
            fast_display: desk.is_some_and(|d| d.refresh >= 120),
            notch: desk.is_some_and(|d| d.notch),
            captions: boncuk_host::captions::available(),
            version: self.handle.package_info().version.to_string(),
            waiting: inner.waiting.take(),
            update: self.update.lock().unwrap().view(),
            queue,
            hint: hint.flatten(),
            is_default: system::opens_here(false),
            opens_pictures: system::opens_here(true),
            news,
            coffee: crate::commands::COFFEE.is_some(),
            asks_permits,
            permissions,
            folders,
        }
    }

    /// Tells every page that something changed. They ask for the snapshot.
    pub fn changed(&self) {
        let _ = self.handle.emit("changed", ());
    }

    pub fn notice(&self, name: &str, detail: impl Into<String>) {
        let detail = detail.into();
        if !detail.is_empty() {
            eprintln!("{name}: {detail}");
        }
        let _ = self.handle.emit("notice", json!({ "name": name, "detail": detail }));
    }

    pub(crate) fn library_changed(&self) {
        let _ = self.handle.emit("library", ());
    }

    pub fn sound(&self, name: &'static str, volume: f32) {
        let inner = self.lock();
        // No interface sound while something is recorded.
        if inner.phase.is_busy() {
            return;
        }
        let sounds = inner.settings.sounds;
        drop(inner);
        on_stage(&self.handle, move |stage| {
            stage.play(name, volume, sounds);
        });
    }

    fn sound_now(&self, name: &'static str) -> Duration {
        let sounds = self.lock().settings.sounds;
        ask_stage(&self.handle, move |stage| stage.play(name, 1.0, sounds)).unwrap_or_default()
    }

    // Settings

    /// Saves a value that came from a window and needs no answer.
    pub fn remember(self: &Arc<Self>, key: &str, value: Value) {
        if let Err(e) = self.set(key, value) {
            eprintln!("{key} was not saved: {e}");
        }
    }

    pub fn set(self: &Arc<Self>, key: &str, value: Value) -> Result<(), String> {
        let mut inner = self.lock();
        let old = inner.settings.clone();
        let next = old.with(key, value)?;
        if next == old {
            return Ok(());
        }
        next.save(&self.data.join("settings.json")).map_err(|e| e.to_string())?;
        inner.settings = next.clone();
        drop(inner);
        let applied = match key {
            "openAtLogin" => system::open_at_login(next.open_at_login),
            "openShortcut" | "recordShortcut" | "clipboardShortcut" => self.register_shortcuts(),
            _ => Ok(()),
        };
        if let Err(e) = applied {
            // The old value worked. It goes back to the disk too.
            if let Err(e) = old.save(&self.data.join("settings.json")) {
                eprintln!("{key} was not put back: {e}");
            }
            self.lock().settings = old;
            if key.ends_with("Shortcut") {
                let _ = self.register_shortcuts();
            }
            self.changed();
            return Err(e);
        }
        if key == "clipboard" {
            self.watch_clipboard();
        }
        if key == "clipLimit"
            && let Err(e) = self.clips().shorten(next.clip_limit as usize)
        {
            self.notice("failed", e.to_string());
        }
        if key == "keepHours" {
            library::throw_away_old(&self.own_folders(), next.keep_hours);
            self.library_changed();
        }
        on_stage(&self.handle, move |stage| stage.apply(&next));
        self.changed();
        Ok(())
    }

    fn register_shortcuts(&self) -> Result<(), String> {
        let settings = self.settings();
        let keys = self.handle.global_shortcut();
        let _ = keys.unregister_all();
        for text in [&settings.open_shortcut, &settings.record_shortcut, &settings.clipboard_shortcut] {
            let shortcut: Shortcut = text.parse().map_err(|_| "this shortcut cannot be used")?;
            keys.register(shortcut).map_err(|e| e.to_string())?;
        }
        Ok(())
    }

    // The panel

    pub fn toggle_panel(self: &Arc<Self>) {
        let app = self.clone();
        on_stage(&self.handle, move |stage| {
            let open = stage.is_open();
            app.sound(if open { "kapa" } else { "ac" }, 1.0);
            if open {
                stage.close_panel();
                app.panel_closed();
            } else {
                // One thing at a time, as the clipboard does with the panel.
                stage.close_clips();
                stage.open_panel();
                app.panel_opened();
            }
        });
    }

    /// Puts the bead into the menu bar, or hangs it up again.
    pub fn tuck(self: &Arc<Self>, tucked: bool) {
        let app = self.clone();
        std::thread::spawn(move || {
            app.sound(if tucked { "kapa" } else { "ac" }, 1.0);
            app.remember("tucked", tucked.into());
            if tucked {
                app.close_panel();
            }
        });
    }

    /// The icon in the menu bar was pressed, or its menu opens the panel. A bead that was
    /// put away hangs up again first: people look for it there.
    pub fn open_from_icon(self: &Arc<Self>) {
        let app = self.clone();
        std::thread::spawn(move || {
            if !app.is_open() && app.settings().tucked {
                app.remember("tucked", false.into());
            }
            app.toggle_panel();
        });
    }

    /// Closes the panel when nothing is being recorded.
    fn close_panel(self: &Arc<Self>) {
        if self.lock().phase.is_busy() {
            return;
        }
        let app = self.clone();
        on_stage(&self.handle, move |stage| {
            if stage.is_open() {
                stage.close_panel();
                app.panel_closed();
            }
        });
    }

    /// The person went on with something else: a click that is not on us, or another app
    /// that came to the front (`switched`). What is open makes way.
    pub fn went_elsewhere(self: &Arc<Self>, switched: bool) {
        // The question of macOS has a window that is not ours.
        if self.asking.load(Ordering::Relaxed) {
            return;
        }
        let app = self.clone();
        on_stage(&self.handle, move |stage| {
            let settings = app.handle.get_webview_window("settings");
            if !(settings.is_some() || stage.has_clips() || stage.is_open()) || stage.is_story() || stage.is_choosing_file() {
                return;
            }
            if switched && app.answered.lock().unwrap().is_some_and(|at| at.elapsed() < Duration::from_secs(1)) {
                return;
            }
            let whose = if switched { watch::whose_front() } else { Some(watch::whose_under(stage.main_thread())) };
            let Some(whose) = whose else { return };
            // The way to a permission goes through there, and back.
            if whose == Whose::Settings && app.aside.load(Ordering::Relaxed) {
                return;
            }
            if let Some(settings) = settings {
                let _ = settings.close();
            }
            stage.close_clips();
            // They fetch the file that the panel waits for.
            if whose == Whose::Files && app.awaits_file.load(Ordering::Relaxed) {
                return;
            }
            app.close_panel();
        });
    }

    fn panel_opened(self: &Arc<Self>) {
        self.aside.store(false, Ordering::Relaxed);
        let app = self.clone();
        std::thread::spawn(move || {
            app.show_overlays();
            app.daily();
        });
    }

    fn panel_closed(self: &Arc<Self>) {
        let app = self.clone();
        std::thread::spawn(move || {
            app.set_meter(false);
            {
                let mut inner = app.lock();
                inner.playback = None;
                if let Some(next) = matches!(inner.phase, Phase::Confirming(_)).then(|| inner.phase.next(Action::Cancel)) {
                    inner.phase = next.unwrap_or_default();
                }
            }
            app.show_overlays();
            app.changed();
            // A new version that found Boncuk in use does not wait for hours.
            std::thread::sleep(Duration::from_secs(20));
            app.update_by_itself();
        });
    }

    /// Camera and picture are on the screen while the panel is open or a recording
    /// needs them. The camera light is off at all other times.
    pub fn show_overlays(self: &Arc<Self>) {
        let (settings, phase, load) = {
            let inner = self.lock();
            (inner.settings.clone(), inner.phase, !inner.has_picture)
        };
        let live = matches!(phase, Phase::Starting(Kind::Screen) | Phase::Recording(Kind::Screen) | Phase::Paused(Kind::Screen));
        let camera = settings.use_camera && Permission::Camera.granted();
        let picture = settings.picture.clone().map(PathBuf::from).filter(|p| p.exists());
        let result = ask_stage(&self.handle, move |stage| {
            if load && let Some(picture) = &picture {
                let _ = stage.overlays.set_picture(picture);
            }
            let here = live || stage.is_open();
            stage.overlays.set_editable(!live && phase == Phase::Idle);
            let camera = stage.overlays.show(Which::Camera, here && camera);
            let has = stage.overlays.has_picture();
            let picture = stage.overlays.show(Which::Picture, here && settings.use_picture && has);
            (has, camera.and(picture), stage.overlays.windows())
        });
        let Some((has, shown, windows)) = result else { return };
        let mut inner = self.lock();
        inner.has_picture = has;
        let kept = match &inner.recording {
            Some(recording) => recording.set_windows(&windows),
            None => Ok(()),
        };
        drop(inner);
        if let Err(e) = shown.and(kept) {
            self.notice("failed", e);
        }
    }

    pub fn switch(self: &Arc<Self>, name: &str, on: bool) -> Result<(), String> {
        match name {
            "useCamera" if on && !self.ask_for(Permission::Camera) => {
                Permission::Camera.open_settings();
                self.notice("needCamera", "");
                return Ok(());
            }
            "usePicture" if on && !self.lock().has_picture && self.settings().picture.is_none() => {
                return if self.choose_picture() { self.switch(name, true) } else { Ok(()) };
            }
            _ => {}
        }
        self.set(name, on.into())?;
        let mut inner = self.lock();
        if let Some(recording) = &mut inner.recording {
            match name {
                "useMicrophone" => recording.set_microphone(on)?,
                "useMacSound" => recording.set_mac_sound(on),
                _ => {}
            }
        }
        drop(inner);
        self.show_overlays();
        Ok(())
    }

    pub fn choose_picture(self: &Arc<Self>) -> bool {
        let Some(path) = ask_person(&self.handle, |stage, reply| stage.choose_file(true, reply)) else { return false };
        let chosen = path.clone();
        match ask_stage(&self.handle, move |stage| stage.overlays.set_picture(&chosen)) {
            Some(Ok(())) => {
                self.lock().has_picture = true;
                self.remember("picture", json!(path));
                true
            }
            _ => {
                self.notice("badPicture", "");
                false
            }
        }
    }

    // Phases

    /// Moves the state machine. `false` when the action makes no sense now.
    fn step(&self, action: Action) -> bool {
        let mut inner = self.lock();
        if matches!(action, Action::Ask(_)) && self.quitting.load(Ordering::Relaxed) {
            return false;
        }
        let Some(next) = inner.phase.next(action) else { return false };
        inner.phase = next;
        drop(inner);
        on_stage(&self.handle, move |stage| {
            stage.set_live(next.is_live());
            stage.overlays.set_editable(next == Phase::Idle);
        });
        self.line.ring();
        self.changed();
        true
    }

    pub fn ask(&self, kind: Kind) {
        if self.step(Action::Ask(kind)) {
            self.lock().playback = None;
            self.sound("sec", 1.0);
        }
    }

    pub fn cancel(&self) {
        if self.step(Action::Cancel) {
            // An open choice ends without an answer, which `pick` takes for a no.
            on_stage(&self.handle, |stage| {
                if stage.picker.take().is_some() {
                    stage.hide_panel(false);
                }
            });
            self.sound("tik", 1.0);
        }
    }

    pub fn record_from_anywhere(self: &Arc<Self>) {
        let app = self.clone();
        std::thread::spawn(move || {
            if app.lock().phase.is_live() {
                return app.stop();
            }
            let was_open = ask_stage(&app.handle, |stage| {
                let open = stage.is_open();
                if !open {
                    stage.open_panel();
                }
                open
            });
            if was_open == Some(false) {
                app.lock().waiting = Some("record");
                app.panel_opened();
            }
            let _ = app.handle.emit("record", ());
        });
    }

    /// Return was pressed. For voice, `head` is where to record and `selection` what
    /// to say again, both in bars of the waveform.
    pub fn confirm(self: &Arc<Self>, head: u64, selection: Option<(u64, u64)>) {
        let Phase::Confirming(kind) = self.lock().phase else { return };
        if !self.step(Action::Confirm) {
            return;
        }
        let attempt = {
            let mut inner = self.lock();
            inner.attempt += 1;
            inner.attempt
        };
        let result = match kind {
            Kind::Screen => self.start_screen(attempt),
            Kind::Voice => self.start_voice(attempt, head, selection),
        };
        if !matches!(result, Ok(true)) {
            if self.is_starting(attempt) {
                self.step(Action::Cancel);
            }
            if kind == Kind::Screen {
                on_stage(&self.handle, |stage| {
                    stage.film(None);
                });
            }
            self.show_overlays();
        }
        if let Err(e) = result {
            self.notice("failed", e);
        }
    }

    /// False as soon as the person has backed out.
    fn is_starting(&self, attempt: u64) -> bool {
        let inner = self.lock();
        inner.attempt == attempt && matches!(inner.phase, Phase::Starting(_))
    }

    /// Three, two, one, in the eye of the bead and in the panel. `false` when the
    /// person backed out.
    fn count_down(&self, attempt: u64) -> bool {
        let seconds = self.settings().countdown;
        for left in (1..=seconds).rev() {
            on_stage(&self.handle, move |stage| stage.bead.count(Some(left)));
            let _ = self.handle.emit("count", left);
            self.sound_now("tik");
            for _ in 0..20 {
                std::thread::sleep(Duration::from_millis(50));
                if !self.is_starting(attempt) {
                    break;
                }
            }
            if !self.is_starting(attempt) {
                break;
            }
        }
        on_stage(&self.handle, |stage| stage.bead.count(None));
        let _ = self.handle.emit("count", 0);
        self.is_starting(attempt)
    }

    /// The panel shows what Boncuk does by itself until the person has seen it.
    fn asks_setup(&self) -> bool {
        !self.settings().setup_seen
    }

    fn ask_for(self: &Arc<Self>, permission: Permission) -> bool {
        if permission.granted() {
            return true;
        }
        self.step_aside(true);
        self.asking.store(true, Ordering::Relaxed);
        let granted = permission.ask();
        self.asking.store(false, Ordering::Relaxed);
        *self.answered.lock().unwrap() = Some(Instant::now());
        if granted {
            self.step_aside(false);
        }
        granted
    }

    /// Asks before anything is recorded. When macOS does not show its question, the
    /// right page of System Settings opens instead.
    pub fn permit(self: &Arc<Self>, permission: Permission) {
        let before = permission.state();
        if !self.ask_for(permission) {
            self.open_page(permission, before);
        }
        self.changed();
    }

    /// The first question about the screen has its own way to System Settings. A second
    /// window beside it would only confuse.
    fn open_page(self: &Arc<Self>, permission: Permission, before: Grant) {
        let settled = match permission {
            Permission::Screen => self.settings().screen_asked,
            Permission::Paste => self.settings().paste_asked,
            _ => before == Grant::Denied,
        };
        if settled {
            permission.open_settings();
        }
        if permission == Permission::Screen {
            self.remember("screenAsked", true.into());
        }
        if permission == Permission::Paste {
            self.remember("pasteAsked", true.into());
        }
    }

    fn need(self: &Arc<Self>, permission: Permission, notice: &str) -> bool {
        let before = permission.state();
        if self.ask_for(permission) {
            return true;
        }
        self.open_page(permission, before);
        self.notice(notice, "");
        false
    }

    // Screen

    fn start_screen(self: &Arc<Self>, attempt: u64) -> Result<bool, String> {
        let settings = self.settings();
        if !self.need(Permission::Screen, "needScreen") {
            return Ok(false);
        }
        if settings.use_microphone && !self.need(Permission::Microphone, "needMicrophone") {
            return Ok(false);
        }
        if system::free_space(&self.data).is_some_and(|free| free < DISK_WARN) {
            self.notice("diskFull", "");
            return Ok(false);
        }
        self.open_folder(Kind::Screen)?;
        let area = self.area();
        let only = ask_stage(&self.handle, |stage| {
            let all = Display::all(stage.main_thread());
            (all.len() == 1).then(|| all[0].id)
        });
        let target = match only.flatten() {
            Some(id) if area == Area::Display => Some(Target::Display(id)),
            _ => self.pick(area),
        };
        let Some(mut target) = target else { return Ok(false) };
        ask_stage(&self.handle, move |stage| {
            stage.film(Some(target));
        });
        self.show_overlays();
        if !self.count_down(attempt) {
            return Ok(false);
        }
        // The window may have moved while the bead was counting.
        if let Target::Window { id, frame } = &mut target {
            let Some(now) = window_frame(*id) else {
                self.notice("windowGone", "");
                return Ok(false);
            };
            *frame = now;
        }
        let desk = ask_stage(&self.handle, move |stage| (stage.film(Some(target)), stage.overlays.windows()));
        let (desk, windows) = desk.ok_or("no display")?;

        // The microphone opens only after the sound has ended.
        std::thread::sleep(self.sound_now("basla"));
        let session = self.data.join("recordings").join(format!("{}", library::now()));
        let options = Options {
            target,
            // 120 on a slower display would only write every frame twice.
            frame_rate: settings.frame_rate.min(if desk.refresh >= 120 { 120 } else { 60 }),
            quality: settings.quality,
            resolution: settings.resolution,
            show_cursor: settings.show_cursor,
            microphone: settings.microphone.clone(),
            use_microphone: settings.use_microphone,
            use_mac_sound: settings.use_mac_sound,
        };
        let app = self.clone();
        let on_error = move |error: String| {
            app.notice("stopped", error);
            // The capture queues wait for this call, so stopping needs another thread.
            let app = app.clone();
            std::thread::spawn(move || app.stop());
        };
        let recording = match Recording::start(&session, options, &windows, on_error) {
            Ok(recording) => recording,
            Err(e) => {
                let _ = std::fs::remove_dir_all(&session);
                return Err(e);
            }
        };
        {
            let mut inner = self.lock();
            inner.recording = Some(recording);
            inner.session = session;
            inner.disk_warned = false;
        }
        if !self.step(Action::Started) {
            // Backed out in the last moment. Nothing worth keeping has been recorded.
            let (recording, session) = {
                let mut inner = self.lock();
                (inner.recording.take(), inner.session.clone())
            };
            drop(recording.map(Recording::stop));
            system::move_to_trash(&session)?;
            return Ok(false);
        }
        let app = self.clone();
        std::thread::spawn(move || app.watch());
        Ok(true)
    }

    fn area(&self) -> Area {
        self.lock().settings.area
    }

    fn pick(self: &Arc<Self>, area: Area) -> Option<Target> {
        let (tx, rx) = std::sync::mpsc::channel();
        let words = tongue(&self.settings());
        on_stage(&self.handle, move |stage| {
            stage.hide_panel(true);
            let picker = Picker::open(stage.main_thread(), area, words, move |target| {
                let _ = tx.send(target);
            });
            *stage.picker.borrow_mut() = Some(picker);
        });
        // Whoever closed it early also tidied up, and the next choice may already be open.
        let target = rx.recv().ok()?;
        on_stage(&self.handle, |stage| {
            stage.picker.take();
            stage.hide_panel(false);
        });
        target
    }

    /// Once a second while recording: is there room, and has the window moved?
    fn watch(self: &Arc<Self>) {
        loop {
            std::thread::sleep(Duration::from_secs(1));
            let mut inner = self.lock();
            let Some(recording) = &mut inner.recording else { return };
            let mut gone = false;
            if let Target::Window { id, .. } = recording.target() {
                match window_frame(id) {
                    Some(frame) => {
                        if let Err(e) = recording.follow(frame) {
                            eprintln!("the window could not be followed: {e}");
                        }
                    }
                    None => gone = true,
                }
            }
            let free = system::free_space(&self.data).unwrap_or(u64::MAX);
            let warn = free < DISK_WARN && !std::mem::replace(&mut inner.disk_warned, free < DISK_WARN);
            drop(inner);
            if gone || free < DISK_STOP {
                self.notice(if gone { "windowClosed" } else { "diskStopped" }, "");
                return self.stop();
            }
            if warn {
                self.notice("diskLow", "");
            }
        }
    }

    pub fn pause(&self) {
        if let Some(recording) = &self.lock().recording {
            recording.pause();
        }
        self.step(Action::Pause);
    }

    pub fn resume(&self) {
        if let Some(recording) = &self.lock().recording {
            recording.resume();
        }
        self.step(Action::Resume);
    }

    pub fn stop(self: &Arc<Self>) {
        let (Phase::Recording(kind) | Phase::Paused(kind)) = self.lock().phase else { return };
        // Only the first of two calls gets through.
        if !self.step(Action::Stop) {
            return;
        }
        match kind {
            Kind::Screen => self.stop_screen(),
            Kind::Voice => self.stop_voice(),
        }
    }

    fn stop_screen(self: &Arc<Self>) {
        let (recording, session) = {
            let mut inner = self.lock();
            (inner.recording.take(), inner.session.clone())
        };
        self.show_overlays();
        if let Some(recording) = recording
            && let Err(e) = recording.stop()
        {
            // What reached the disk can still be finished.
            eprintln!("closing the recording: {e}");
        }
        // From here on the panel belongs to the person again. The rest happens in the queue.
        let id = self.enqueue_recording(Kind::Screen, session);
        self.show_hint(Hint { id, name: "queued", copied: false }, true);
        self.step(Action::Finished);
        on_stage(&self.handle, |stage| {
            stage.film(None);
        });
        self.show_overlays();
        self.sound("dur", 1.0);
    }

    pub(crate) fn polish(&self) -> Polish {
        let s = self.settings();
        Polish { noise: s.noise, loudness: s.loudness, soften_plosives: s.soften_plosives }
    }

    /// The name that a recording gets, from the moment it ended.
    pub(crate) fn recording_name(&self, kind: Kind) -> String {
        let words = tongue(&self.settings());
        let what = if kind == Kind::Screen { words.screen_recording() } else { words.voice_recording() };
        let [year, month, day, hour, minute] = system::local_time();
        format!("{what} {year}-{month:02}-{day:02} {hour:02}.{minute:02}")
    }

    // Voice

    /// Listens to the level while the voice tab is open. Nothing is kept.
    pub fn set_meter(&self, on: bool) {
        let mut inner = self.lock();
        if !on || inner.phase.is_busy() || inner.meter.is_some() || !Permission::Microphone.granted() {
            if !on {
                inner.meter = None;
            }
            return;
        }
        let handle = self.handle.clone();
        let (mut peak, mut last) = (0.0f32, 0.0);
        let device = inner.settings.microphone.clone();
        let meter = Microphone::open(
            device.as_deref(),
            move |samples, _, time| {
                peak = samples.iter().fold(peak, |p, s| p.max(s.abs()));
                if time - last > 0.08 {
                    let _ = handle.emit("level", peak);
                    (peak, last) = (0.0, time);
                }
            },
            |e| eprintln!("level: {e}"),
        );
        match meter {
            Ok(meter) => inner.meter = Some(meter),
            Err(e) => eprintln!("level: {e}"),
        }
    }

    fn start_voice(self: &Arc<Self>, attempt: u64, head: u64, selection: Option<(u64, u64)>) -> Result<bool, String> {
        if !self.need(Permission::Microphone, "needMicrophone") {
            return Ok(false);
        }
        self.open_folder(Kind::Voice)?;
        self.set_meter(false);
        if !self.count_down(attempt) {
            return Ok(false);
        }
        std::thread::sleep(self.sound_now("basla"));
        let mut inner = self.lock();
        let (file, path) = inner.voice.new_file()?;
        let (range, over) = match selection {
            Some((from, to)) => (inner.voice.time_of(from.min(to))..inner.voice.time_of(from.max(to)), false),
            None => {
                let at = inner.voice.time_of(head);
                (at..at, true)
            }
        };
        let bars: Arc<Mutex<Vec<f32>>> = Arc::default();
        let (kept, handle, app) = (bars.clone(), self.handle.clone(), self.clone());
        let voice = Voice::start(
            &path,
            inner.settings.microphone.as_deref(),
            move |bar| {
                kept.lock().unwrap_or_else(|e| e.into_inner()).push(bar);
                let _ = handle.emit("bar", bar);
            },
            move |e| {
                app.notice("stopped", e);
                let app = app.clone();
                std::thread::spawn(move || app.stop());
            },
        );
        let voice = match voice {
            Ok(voice) => voice,
            Err(e) => {
                let _ = std::fs::remove_file(&path);
                return Err(e);
            }
        };
        inner.speaking = Some(Speaking { voice, file, bars, range, over });
        drop(inner);
        if !self.step(Action::Started) {
            let speaking = self.lock().speaking.take();
            if let Some(speaking) = speaking {
                let _ = speaking.voice.stop();
                let _ = system::move_to_trash(&path);
            }
            return Ok(false);
        }
        Ok(true)
    }

    fn stop_voice(&self) {
        self.end_voice();
        self.sound("dur", 1.0);
    }

    /// Goes on speaking at once, after the countdown.
    pub fn go_on(self: &Arc<Self>, head: u64, selection: Option<(u64, u64)>) {
        if self.step(Action::Ask(Kind::Voice)) {
            self.lock().playback = None;
            self.confirm(head, selection);
        }
    }

    /// Ten seconds back while speaking, and on from there. At the end of the take the
    /// last ten seconds go. In the middle they are recorded over. Undo brings them back.
    pub fn back(self: &Arc<Self>) {
        if self.lock().phase != Phase::Recording(Kind::Voice) || !self.step(Action::Stop) {
            return;
        }
        let Some(said) = self.end_voice() else { return };
        let head = {
            let mut inner = self.lock();
            let from = said.saturating_sub(BACK);
            if said >= inner.voice.length() {
                inner.voice.cut(from..said);
            }
            inner.voice.bar_of(from)
        };
        let _ = self.handle.emit("head", head);
        self.go_on(head, None);
    }

    /// Keeps what was said. Returns where in the take it ends.
    fn end_voice(&self) -> Option<u64> {
        let mut end = None;
        let speaking = self.lock().speaking.take();
        if let Some(Speaking { voice, file, bars, range, over }) = speaking {
            match voice.stop() {
                Ok(length) => {
                    let bars = std::mem::take(&mut *bars.lock().unwrap_or_else(|e| e.into_inner()));
                    end = Some(range.start + length);
                    let range = if over { range.start..range.start + length } else { range };
                    self.lock().voice.add(file, length, bars, range);
                }
                Err(e) => self.notice("failed", e),
            }
        }
        self.step(Action::Finished);
        end
    }

    pub fn cut(&self, from: u64, to: u64) {
        let mut inner = self.lock();
        inner.playback = None;
        let range = inner.voice.time_of(from)..inner.voice.time_of(to);
        inner.voice.cut(range);
        drop(inner);
        self.sound("at", 1.0);
        self.changed();
    }

    pub fn undo(&self) {
        let mut inner = self.lock();
        inner.playback = None;
        inner.voice.undo();
        drop(inner);
        self.sound("sec", 1.0);
        self.changed();
    }

    /// Plays the take from a bar, or stops.
    pub fn listen(&self, from: Option<u64>) -> Result<(), String> {
        let mut inner = self.lock();
        inner.playback = None;
        if let Some(from) = from {
            let sound = inner.voice.preview()?;
            inner.playback = Some(Playback::start(&sound, inner.voice.time_of(from) as f64 / 1e6)?);
        }
        Ok(())
    }

    /// Puts the take into the queue and clears the desk for the next one.
    pub fn finish_voice(self: &Arc<Self>) -> Result<(), String> {
        let mut inner = self.lock();
        inner.playback = None;
        if inner.voice.length() == 0 || inner.phase != Phase::Idle {
            return Err("nothing to finish".into());
        }
        let folder = inner.voice.folder().to_path_buf();
        let root = self.data.join("queue");
        std::fs::create_dir_all(&root).map_err(|e| e.to_string())?;
        let waits = free_path(&root, &format!("voice-{}", library::now()), "take");
        std::fs::rename(&folder, &waits).map_err(|e| e.to_string())?;
        inner.voice = Desk::open(&folder);
        drop(inner);
        self.enqueue_recording(Kind::Voice, waits);
        self.sound("sec", 1.0);
        self.notice("hintQueued", "");
        Ok(())
    }

    // Other windows

    pub fn open_player(self: &Arc<Self>, path: PathBuf) {
        let entry = match self.library.describe(&path) {
            Ok(entry) => entry,
            Err(e) => return self.notice("cannotOpen", e),
        };
        if self.handle.asset_protocol_scope().allow_file(&path).is_err() {
            return self.notice("cannotOpen", "");
        }
        self.sound("ac", 1.0);
        self.lock().open_files.insert("player".into(), path);
        if let Some(window) = self.handle.get_webview_window("player") {
            let _ = window.emit("open", &entry);
            let _ = window.set_focus();
            return self.make_room();
        }
        let (width, height) = self.player_size(&entry);
        self.make_window("player", &entry.name, width, height, true);
    }

    /// As large as the picture, as long as the display has room around it.
    fn player_size(&self, entry: &crate::library::Entry) -> (f64, f64) {
        // Beside the picture, and above and below it.
        // The question that is asked once has a row of its own.
        let settings = self.settings();
        let asked = if entry.media == Media::Picture { settings.pictures_asked } else { settings.default_asked };
        let around = (36.0, if asked { 160.0 } else { 228.0 });
        let usual = (760.0, 560.0);
        let at = self.handle.cursor_position().ok();
        let display = at.and_then(|p| self.handle.monitor_from_point(p.x, p.y).ok().flatten());
        let Some(display) = display.or_else(|| self.handle.primary_monitor().ok().flatten()) else { return usual };
        if entry.width == 0 || entry.height == 0 {
            return usual;
        }
        let scale = display.scale_factor();
        let (width, height) = (entry.width as f64 / scale, entry.height as f64 / scale);
        let room = (display.size().width as f64 / scale * 0.8, display.size().height as f64 / scale * 0.84);
        let k = ((room.0 - around.0) / width).min((room.1 - around.1) / height).min(1.0);
        ((width * k + around.0).max(usual.0), (height * k + around.1).max(usual.1))
    }

    /// Files from Finder. There is one player, so the first one opens.
    pub fn open_files(handle: &AppHandle, files: Vec<PathBuf>) {
        let Some(app) = handle.try_state::<Arc<Self>>().map(|s| s.inner().clone()) else {
            return EARLY.lock().unwrap().extend(files);
        };
        if let Some(path) = files.into_iter().next() {
            std::thread::spawn(move || app.open_player(path));
        }
    }

    pub fn player_file(&self) -> Option<PathBuf> {
        self.lock().open_files.get("player").cloned()
    }

    pub fn plan_of(&self, path: &Path) -> Option<Plan> {
        self.lock().plans.get(path).cloned()
    }

    pub fn keep_plan(&self, path: PathBuf, plan: Plan) {
        self.lock().plans.insert(path, plan);
    }

    /// Opens the settings, at the pages for one tab of the panel when it is given.
    pub fn open_settings(self: &Arc<Self>, section: Option<Section>) {
        self.sound("ac", 1.0);
        if let Some(window) = self.handle.get_webview_window("settings") {
            if let Some(section) = section {
                let _ = window.emit("section", section);
            }
            let _ = window.set_focus();
            return self.make_room();
        }
        self.lock().section = section;
        self.make_window("settings", "Boncuk", 700.0, 480.0, false);
    }

    /// Asked once by the page of the settings window.
    pub fn section(&self) -> Option<Section> {
        self.lock().section.take()
    }

    fn make_window(self: &Arc<Self>, name: &'static str, title: &str, width: f64, height: f64, resizable: bool) {
        // Tauri knows windows by their address. A window made in the moment another one
        // closes can get its address, and is then thrown away in its place.
        std::thread::sleep(Duration::from_millis(60));
        let made = WebviewWindowBuilder::new(&self.handle, name, WebviewUrl::App(format!("index.html?view={name}").into()))
            .title(title)
            .inner_size(width, height)
            .min_inner_size(width.min(520.0), height.min(400.0))
            .resizable(resizable)
            .decorations(false)
            .transparent(true)
            // On Windows the shadow would be a square around our round corners.
            .shadow(cfg!(target_os = "macos"))
            .center()
            .focused(true)
            .build();
        match made {
            Ok(window) => {
                let _ = window.set_focus();
                self.make_room();
            }
            Err(e) => self.notice("failed", e.to_string()),
        }
    }

    /// The panel floats above everything, so it steps aside for a window. The bar of a
    /// recording is small and stays.
    fn make_room(self: &Arc<Self>) {
        self.close_panel();
    }

    pub fn finish_story(self: &Arc<Self>) {
        let _ = ask_stage(&self.handle, |stage| stage.set_story(false));
        self.remember("storySeen", true.into());
    }

    pub fn show_story(self: &Arc<Self>) {
        let _ = ask_stage(&self.handle, |stage| {
            stage.set_story(true);
            stage.open_panel();
        });
        let _ = self.handle.emit_to("panel", "story", ());
    }

    // The clipboard

    fn clips(&self) -> MutexGuard<'_, Clips> {
        self.clips.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// macOS tells nobody when something is copied. One thread looks at a number once a
    /// second, and only while the history is on.
    fn watch_clipboard(self: &Arc<Self>) {
        {
            let mut inner = self.lock();
            if !inner.settings.clipboard || std::mem::replace(&mut inner.watches_clipboard, true) {
                return;
            }
        }
        let app = self.clone();
        std::thread::spawn(move || {
            let mut last = None;
            loop {
                let limit = {
                    let mut inner = app.lock();
                    if !inner.settings.clipboard {
                        inner.watches_clipboard = false;
                        return;
                    }
                    inner.settings.clip_limit as usize
                };
                let count = clipboard::count();
                if last.replace(count) != Some(count)
                    && let Some(copied) = clipboard::read()
                {
                    let mut clips = app.clips();
                    if app.own_copy.load(Ordering::Relaxed) != count {
                        if let Err(e) = clips.add(copied, limit) {
                            eprintln!("what was copied could not be kept: {e}");
                        }
                        drop(clips);
                        let _ = app.handle.emit("clips", ());
                    }
                }
                std::thread::sleep(Duration::from_secs(1));
            }
        });
    }

    /// macOS saves a picture of the screen as a file and copies nothing. It joins the history,
    /// and what was copied last stays on the clipboard.
    #[cfg(target_os = "macos")]
    pub fn keep_screenshot(self: &Arc<Self>, path: &Path) {
        let limit = self.settings().clip_limit as usize;
        let read = boncuk_host::screenshots::read(path);
        // Reading it was the question, when nobody had asked before.
        if !self.settings().shots_asked {
            self.remember("shotsAsked", true.into());
        }
        let kept = read.and_then(|copied| self.clips().add(copied, limit).map_err(|e| e.to_string()));
        match kept {
            Ok(_) => drop(self.handle.emit("clips", ())),
            Err(e) => eprintln!("the picture of the screen could not be kept: {e}"),
        }
    }

    pub fn list_clips(&self) -> ClipList {
        let clips = self.clips();
        let line = |clip: &Clip| ClipLine {
            id: clip.id,
            path: clips.path(clip.id),
            what: match &clip.what {
                // Enough to recognize and to search.
                What::Text { text } => What::Text { text: text.chars().take(2000).collect() },
                other => other.clone(),
            },
        };
        ClipList { clips: clips.list().iter().map(line).collect(), denied: clipboard::is_denied() }
    }

    /// Puts it where the person was writing: copies it again, makes way, and pastes. Without
    /// the permission for that it stays copied. macOS is asked once, and afterwards the bead
    /// says it every time.
    pub fn use_clip(self: &Arc<Self>, id: u64) -> Result<(), String> {
        {
            let mut clips = self.clips();
            let copied = clips.get(id).ok_or("this is not there any more")?;
            if !clipboard::write(&copied) {
                return Err("the clipboard is in use".into());
            }
            self.own_copy.store(clipboard::count(), Ordering::Relaxed);
            clips.raise(id).map_err(|e| e.to_string())?;
        }
        self.sound("sec", 1.0);
        let _ = self.handle.emit("clips", ());
        let pastes = Permission::Paste.granted();
        ask_stage(&self.handle, move |stage| if pastes { stage.leave_clips() } else { stage.close_clips() });
        let app = self.clone();
        std::thread::spawn(move || {
            if !pastes {
                if !app.settings().paste_asked {
                    app.permit(Permission::Paste);
                } else {
                    app.show_hint(Hint { id: 0, name: "onlyCopied", copied: true }, false);
                }
                return;
            }
            // The app in front needs a moment to get its keys back.
            std::thread::sleep(Duration::from_millis(90));
            let done = ask_stage(&app.handle, |stage| boncuk_host::paste::paste(stage.main_thread()));
            if let Some(Err(e)) = done {
                eprintln!("it was only copied: {e}");
            }
        });
        Ok(())
    }

    /// One clip, or all of them.
    pub fn remove_clips(&self, id: Option<u64>) -> Result<(), String> {
        let mut clips = self.clips();
        match id {
            Some(id) => clips.remove(id),
            None => clips.shorten(0),
        }
        .map_err(|e| e.to_string())?;
        drop(clips);
        self.sound("at", 1.0);
        let _ = self.handle.emit("clips", ());
        Ok(())
    }

    /// A second press closes it again.
    pub fn open_clipboard(self: &Arc<Self>) {
        let app = self.clone();
        std::thread::spawn(move || {
            // The panel makes way, unless it shows a recording.
            app.close_panel();
            let open = ask_stage(&app.handle, |stage| {
                let open = stage.has_clips();
                if stage.is_story() {
                    return None;
                }
                if open {
                    stage.close_clips()
                } else {
                    stage.open_clips()
                }
                Some(!open)
            });
            if let Some(open) = open.flatten() {
                app.sound(if open { "ac" } else { "kapa" }, 1.0);
            }
        });
    }

    pub fn close_clipboard(&self) {
        self.sound("kapa", 1.0);
        on_stage(&self.handle, |stage| stage.close_clips());
    }

    /// The person drags a clip out of the window.
    pub fn drag_clip(&self, id: u64) -> Result<(), String> {
        let load = {
            let clips = self.clips();
            match clips.get(id).ok_or("this is not there any more")? {
                Copied::Text(text) => Load::Text(text),
                Copied::Files(paths) => Load::Files(paths.into_iter().filter(|p| p.exists()).collect()),
                Copied::Picture { png, .. } => {
                    // Under a name that people can live with, because it may end in a folder.
                    let folder = std::env::temp_dir().join("boncuk-clips");
                    let file = folder.join(format!("{} {id}.png", tongue(&self.settings()).dragged()));
                    std::fs::create_dir_all(&folder).and_then(|()| std::fs::write(&file, png)).map_err(|e| e.to_string())?;
                    Load::Files(vec![file])
                }
            }
        };
        if matches!(&load, Load::Files(paths) if paths.is_empty()) {
            return Err("the files are gone".into());
        }
        on_stage(&self.handle, move |stage| stage.drag_clip(load));
        Ok(())
    }

    // Once a day

    /// Old recordings, updates and announcements. Runs when Boncuk starts and when the
    /// panel is opened, and a few times a day for people who only use the bead.
    fn daily(self: &Arc<Self>) {
        let settings = self.settings();
        library::throw_away_old(&self.own_folders(), settings.keep_hours);
        if library::now().saturating_sub(self.looked.load(Ordering::Relaxed)) >= LOOK {
            self.looked.store(library::now(), Ordering::Relaxed);
            if let Err(e) = self.look_for_update() {
                eprintln!("looking for an update: {e}");
            }
        }
        if library::now().saturating_sub(settings.last_check) < DAY {
            return;
        }
        self.remember("lastCheck", library::now().into());
        if !settings.announcements {
            return;
        }
        let Some(newest) = self.fetch_news().and_then(|all| all.into_iter().next()) else { return };
        if newest.id != settings.last_announcement {
            self.remember("lastAnnouncement", newest.id.clone().into());
            if settings.last_announcement.is_empty() {
                // Somebody who has just met Boncuk has missed nothing.
                return self.read_news(&newest.id);
            }
            system::notify(&newest.id, &newest.title, &newest.text, newest.link.as_deref());
            self.changed();
        }
    }

    /// The announcement that waits in the panel.
    fn unread(&self) -> Option<News> {
        let settings = self.settings();
        if !settings.announcements || settings.last_announcement == settings.seen_announcement {
            return None;
        }
        self.news(false).into_iter().find(|n| n.id == settings.last_announcement)
    }

    pub fn read_news(self: &Arc<Self>, id: &str) {
        self.remember("seenAnnouncement", id.into());
        self.changed();
    }

    /// The published announcements. They are kept for when there is no network.
    fn fetch_news(&self) -> Option<Vec<News>> {
        #[allow(unused_mut)]
        let mut link = NEWS.to_string();
        #[cfg(debug_assertions)]
        if let Some(other) = std::env::var("BONCUK_NEWS").ok().filter(|link| !link.is_empty()) {
            link = other;
        }
        let found = system::fetch(&link)?;
        let all = news::read(&found, tongue(&self.settings()).code(), VERSION);
        if !all.is_empty()
            && let Err(e) = write_atomically(&self.data.join("news.json"), &found)
        {
            eprintln!("the announcements were not kept: {e}");
        }
        Some(all)
    }

    /// Everything Boncuk had to say, the newest first: from the network when the person
    /// allows it, else what was read last, else what this version brought along.
    pub fn news(&self, look: bool) -> Vec<News> {
        let settings = self.settings();
        let code = tongue(&settings).code();
        let fresh = if look && settings.announcements { self.fetch_news() } else { None };
        let kept = || std::fs::read(self.data.join("news.json")).ok().map(|file| news::read(&file, code, VERSION));
        fresh
            .filter(|all| !all.is_empty())
            .or_else(kept)
            .filter(|all| !all.is_empty())
            .unwrap_or_else(|| news::read(news::BUILT_IN, code, VERSION))
    }

    /// The app is quitting. A recording is closed, and finished at the next start.
    pub fn close(&self) {
        self.close_queue();
        let recording = self.lock().recording.take();
        if let Some(recording) = recording
            && let Err(e) = recording.stop()
        {
            eprintln!("closing the recording: {e}");
        }
        let speaking = self.lock().speaking.take();
        if let Some(speaking) = speaking {
            let _ = speaking.voice.stop();
        }
    }
}
