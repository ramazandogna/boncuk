//! What the pages can ask for. All of these run away from the main thread.

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::Ordering;

use boncuk_core::library::Media;
use boncuk_core::news::News;
use boncuk_core::phase::Kind;
use boncuk_core::settings::{CaptionLanguage, write_atomically};
use boncuk_host::captions::{self, Line};
use boncuk_host::host::Pane;
use boncuk_host::microphone::{self, Device};
use boncuk_host::render::{Choice, Guess};
use boncuk_host::shrink::{Level, Plan};
use boncuk_host::system::Permission;
use boncuk_host::{media, picture, system};
use serde_json::{Map, Value};
use tauri::ipc::{Invoke, Response};
use tauri::{Emitter, State};

use crate::app::{App, ClipList, Section, Snapshot, tongue};
use crate::library::Entry;
use crate::stage::{ask_person, on_stage};

type Shared<'a> = State<'a, Arc<App>>;
type Answer<T = ()> = Result<T, String>;

pub fn all() -> impl Fn(Invoke) -> bool + Send + Sync + 'static {
    tauri::generate_handler![
        snapshot,
        layout,
        hand,
        set,
        switch,
        ask,
        cancel,
        confirm,
        pause,
        resume,
        stop,
        meter,
        go_on,
        back,
        cut,
        undo,
        listen,
        finish_voice,
        sound,
        microphones,
        library,
        thumbnail,
        open,
        choose,
        copy,
        remove,
        reveal,
        settings,
        section,
        clips,
        use_clip,
        remove_clips,
        drag_clip,
        open_clipboard,
        close_clipboard,
        player_file,
        beside,
        waveform,
        plan,
        shrink,
        choose_media,
        media_file,
        await_file,
        render_guess,
        render,
        job,
        move_job,
        remove_job,
        place_job,
        tidy_queue,
        open_panel,
        end_hint,
        write_captions,
        position,
        set_position,
        link,
        read_news,
        end_setup,
        story,
        end_story,
        news,
        open_news,
        permit,
        permit_documents,
        permit_shots,
        end_permits,
        make_default,
        check_update,
        install_update,
        choose_folder,
        full_screen,
        restart,
        quit
    ]
}

#[tauri::command(async)]
fn snapshot(app: Shared) -> Snapshot {
    app.snapshot()
}

#[tauri::command(async)]
fn layout(app: Shared, window: tauri::WebviewWindow, width: f64, height: f64, panes: Vec<Pane>) {
    let clips = window.label() == "clips";
    on_stage(&app.handle, move |stage| match clips {
        true => stage.layout_clips(width, height, panes),
        false => stage.layout(width, height, panes),
    });
}

/// The pointer is over something that can be pressed, or not any more.
#[tauri::command(async)]
fn hand(app: Shared, on: bool) {
    on_stage(&app.handle, move |stage| stage.set_hand(on));
}

#[tauri::command(async)]
fn set(app: Shared, key: String, value: Value) -> Answer {
    app.set(&key, value)
}

#[tauri::command(async)]
fn switch(app: Shared, name: String, on: bool) -> Answer {
    app.switch(&name, on)
}

#[tauri::command(async)]
fn ask(app: Shared, kind: Kind) {
    app.ask(kind);
}

#[tauri::command(async)]
fn cancel(app: Shared) {
    app.cancel();
}

#[tauri::command(async)]
fn confirm(app: Shared, head: u64, selection: Option<(u64, u64)>) {
    app.confirm(head, selection);
}

#[tauri::command(async)]
fn pause(app: Shared) {
    app.pause();
}

#[tauri::command(async)]
fn resume(app: Shared) {
    app.resume();
}

#[tauri::command(async)]
fn stop(app: Shared) {
    app.stop();
}

#[tauri::command(async)]
fn meter(app: Shared, on: bool) {
    app.set_meter(on);
}

#[tauri::command(async)]
fn go_on(app: Shared, head: u64, selection: Option<(u64, u64)>) {
    app.go_on(head, selection);
}

#[tauri::command(async)]
fn back(app: Shared) {
    app.back();
}

#[tauri::command(async)]
fn cut(app: Shared, from: u64, to: u64) {
    app.cut(from, to);
}

#[tauri::command(async)]
fn undo(app: Shared) {
    app.undo();
}

#[tauri::command(async)]
fn listen(app: Shared, from: Option<u64>) -> Answer {
    app.listen(from)
}

#[tauri::command(async)]
fn finish_voice(app: Shared) -> Answer {
    app.finish_voice()
}

#[tauri::command(async)]
fn sound(app: Shared, name: String) {
    let known = ["ac", "kapa", "tik", "sec", "at", "bitti"];
    if let Some(name) = known.into_iter().find(|k| *k == name) {
        app.sound(name, 1.0);
    }
}

#[tauri::command(async)]
fn microphones() -> Vec<Device> {
    microphone::devices()
}

#[tauri::command(async)]
fn library(app: Shared) -> Vec<Entry> {
    app.library.list(&app.all_folders())
}

#[tauri::command(async)]
fn thumbnail(path: PathBuf, longest: Option<u32>) -> Answer<Response> {
    picture::thumbnail(&path, longest.unwrap_or(192)).map(Response::new)
}

#[tauri::command(async)]
fn open(app: Shared, path: PathBuf) {
    app.open_player(path);
}

/// Opens the next picture of the folder, or the one before. Only this looks into the
/// folder, because macOS may ask the person about it. `false` when there is no other.
#[tauri::command(async)]
fn beside(app: Shared, path: PathBuf, back: bool) -> bool {
    let next = boncuk_core::library::beside(&path, back).ok().flatten();
    let found = next.is_some();
    if let Some(next) = next {
        app.open_player(next);
    }
    found
}

#[tauri::command(async)]
fn choose(app: Shared) {
    if let Some(path) = ask_person(&app.handle, |stage, reply| stage.choose_file(false, reply)) {
        app.open_player(path);
    }
}

#[tauri::command(async)]
fn copy(app: Shared, path: PathBuf) {
    if path.exists() && system::copy_file(&path) {
        app.sound("bitti", 1.0);
        app.notice("copied", "");
    }
}

/// Only our own recordings can be thrown away from the list.
#[tauri::command(async)]
fn remove(app: Shared, path: PathBuf) -> Answer {
    if !system::is_marked(&path) {
        return Err("this file is not a recording of Boncuk".into());
    }
    system::move_to_trash(&path)?;
    app.sound("at", 1.0);
    app.notice("trashed", "");
    let _ = app.handle.emit("library", ());
    Ok(())
}

#[tauri::command(async)]
fn reveal(path: PathBuf) {
    system::show_in_finder(&path);
}

#[tauri::command(async)]
fn settings(app: Shared, section: Option<Section>) {
    app.open_settings(section);
}

#[tauri::command(async)]
fn clips(app: Shared) -> ClipList {
    app.list_clips()
}

#[tauri::command(async)]
fn use_clip(app: Shared, id: u64) -> Answer {
    app.use_clip(id)
}

#[tauri::command(async)]
fn remove_clips(app: Shared, id: Option<u64>) -> Answer {
    app.remove_clips(id)
}

#[tauri::command(async)]
fn drag_clip(app: Shared, id: u64) -> Answer {
    app.drag_clip(id)
}

#[tauri::command(async)]
fn open_clipboard(app: Shared) {
    app.open_clipboard();
}

#[tauri::command(async)]
fn close_clipboard(app: Shared) {
    app.close_clipboard();
}

#[tauri::command(async)]
fn section(app: Shared) -> Option<Section> {
    app.section()
}

#[tauri::command(async)]
fn player_file(app: Shared) -> Answer<Entry> {
    app.library.describe(&app.player_file().ok_or("no file is open")?)
}

#[tauri::command(async)]
fn waveform(path: PathBuf, count: usize) -> Answer<Vec<f32>> {
    media::waveform(&path, count.clamp(1, 2000))
}

#[tauri::command(async)]
fn plan(app: Shared, path: PathBuf) -> Answer<Plan> {
    if let Some(plan) = app.plan_of(&path) {
        return Ok(plan);
    }
    let plan = Plan::make(&path)?;
    app.keep_plan(path, plan.clone());
    Ok(plan)
}

/// The smaller copy, or nothing when it would not be worth it.
#[tauri::command(async)]
fn shrink(app: Shared, path: PathBuf, level: Level) -> Answer<Option<Entry>> {
    let plan = app.plan_of(&path).map_or_else(|| Plan::make(&path), Ok)?;
    let name = format!("{}, {}", path.file_stem().unwrap_or_default().to_string_lossy(), tongue(&app.settings()).small());
    let handle = app.handle.clone();
    let kind = if Media::of(&path) == Some(Media::Sound) { Kind::Voice } else { Kind::Screen };
    let folder = app.open_folder(kind)?;
    let made = plan.run(&path, level, &folder, &name, move |done| {
        let _ = handle.emit("progress", done);
    })?;
    let Some(made) = made else { return Ok(None) };
    system::mark(&made)?;
    system::copy_file(&made);
    app.sound("bitti", 1.0);
    let _ = app.handle.emit("library", ());
    app.library.describe(&made).map(Some)
}

/// The file for a new copy. Nothing when the person changed their mind.
#[tauri::command(async)]
fn choose_media(app: Shared) -> Answer<Option<Entry>> {
    let chosen = ask_person(&app.handle, |stage, reply| stage.choose_file(false, reply));
    chosen.map(|path| media_file(app, path)).transpose()
}

#[tauri::command(async)]
fn media_file(app: Shared, path: PathBuf) -> Answer<Entry> {
    match app.library.describe(&path)? {
        entry if entry.media == Media::Picture => Err("a picture cannot be rendered".into()),
        entry => Ok(entry),
    }
}

/// The page shows a place to drop a file on.
#[tauri::command(async)]
fn await_file(app: Shared, on: bool) {
    app.awaits_file.store(on, Ordering::Relaxed);
}

#[tauri::command(async)]
fn render_guess(app: Shared, path: PathBuf, choice: Choice) -> Answer<Guess> {
    app.guess_render(&path, choice)
}

#[tauri::command(async)]
fn render(app: Shared, path: PathBuf, choice: Choice) -> Answer {
    app.start_render(path, choice)
}

/// Stops a job, or lets it go on.
#[tauri::command(async)]
fn job(app: Shared, id: u64, on: bool) {
    if on { app.resume_job(id) } else { app.stop_job(id) }
}

#[tauri::command(async)]
fn move_job(app: Shared, id: u64, to: usize) {
    app.move_job(id, to);
}

#[tauri::command(async)]
fn remove_job(app: Shared, id: u64) -> Answer {
    app.remove_job(id)
}

#[tauri::command(async)]
fn place_job(app: Shared, id: u64) {
    app.place_job(id);
}

#[tauri::command(async)]
fn tidy_queue(app: Shared) {
    app.tidy_queue();
}

/// The message under the bead was pressed.
#[tauri::command(async)]
fn open_panel(app: Shared) {
    if !app.is_open() {
        app.toggle_panel();
    }
}

#[tauri::command(async)]
fn end_hint(app: Shared) {
    on_stage(&app.handle, |stage| stage.end_hint());
}

#[tauri::command(async)]
fn write_captions(app: Shared, path: PathBuf) -> Answer<Vec<Line>> {
    let language = app.settings().caption_language;
    let locale = match language {
        CaptionLanguage::Tr => "tr_TR",
        CaptionLanguage::En => "en_US",
        CaptionLanguage::Ja => "ja_JP",
    };
    let bytes = std::fs::metadata(&path).map_err(|e| e.to_string())?.len();
    let key = format!("{locale} {bytes} {}", path.display());
    let saved = app.data().join("captions.json");
    let mut known = read_map(&saved);
    if let Some(lines) = known.get(&key).and_then(|v| serde_json::from_value(v.clone()).ok()) {
        return Ok(lines);
    }
    let lines = captions::make(&path, locale)?;
    if !lines.is_empty() {
        known.insert(key, serde_json::to_value(&lines).map_err(|e| e.to_string())?);
        save_map(&saved, &known);
    }
    Ok(lines)
}

fn read_map(path: &Path) -> Map<String, Value> {
    std::fs::read(path).ok().and_then(|d| serde_json::from_slice(&d).ok()).unwrap_or_default()
}

/// Leaves out what belongs to files that are gone.
fn save_map(path: &Path, map: &Map<String, Value>) {
    let exists = |key: &str| key.find('/').is_some_and(|i| Path::new(&key[i..]).exists());
    let kept: Map<_, _> = map.iter().filter(|(k, _)| exists(k)).map(|(k, v)| (k.clone(), v.clone())).collect();
    if let Err(e) = serde_json::to_vec(&kept).map_err(Into::into).and_then(|d| write_atomically(path, &d)) {
        eprintln!("{} was not saved: {e}", path.display());
    }
}

/// Where the person stopped watching, in seconds.
#[tauri::command(async)]
fn position(app: Shared, path: PathBuf) -> f64 {
    read_map(&app.data().join("positions.json")).get(&*path.to_string_lossy()).and_then(Value::as_f64).unwrap_or(0.0)
}

#[tauri::command(async)]
fn set_position(app: Shared, path: PathBuf, seconds: f64) {
    let file = app.data().join("positions.json");
    let mut all = read_map(&file);
    let key = path.to_string_lossy().into_owned();
    if seconds > 0.0 {
        all.insert(key, seconds.into())
    } else {
        all.remove(&key)
    };
    save_map(&file, &all);
}

/// Where people can buy a coffee. While there is no page, Boncuk says that it is coming.
pub const COFFEE: Option<&str> = None;

/// Opens one of our own pages in the browser. Pages cannot open anything else.
#[tauri::command(async)]
fn link(app: Shared, name: String) {
    let turkish = crate::app::tongue(&app.settings()).code() == "tr";
    match name.as_str() {
        "author" => system::open_link("https://ramazandogna.com"),
        "coffee" => COFFEE.into_iter().for_each(system::open_link),
        "project" => system::open_link("https://github.com/ramazandogna/boncuk"),
        "site" => system::open_link("https://boncuk.ramazandogna.com"),
        // These are written in Turkish and in English.
        "privacy" if turkish => system::open_link("https://boncuk.ramazandogna.com/tr/gizlilik/"),
        "privacy" => system::open_link("https://boncuk.ramazandogna.com/privacy/"),
        "changes" => system::open_link("https://github.com/ramazandogna/boncuk/blob/main/CHANGELOG.md"),
        "problem" => system::open_link("https://github.com/ramazandogna/boncuk/issues/new/choose"),
        _ => {}
    }
}

#[tauri::command(async)]
fn news(app: Shared) -> Vec<News> {
    app.news(true)
}

#[tauri::command(async)]
fn open_news(app: Shared, id: String) {
    if let Some(link) = app.news(false).into_iter().find(|n| n.id == id).and_then(|n| n.link) {
        system::open_link(&link);
    }
}

#[tauri::command(async)]
fn read_news(app: Shared, id: String) {
    app.read_news(&id);
}

/// The person has seen that Boncuk counts, and what it does by itself.
#[tauri::command(async)]
fn end_setup(app: Shared) {
    app.remember("setupSeen", true.into());
    // It is on from the start, but the system learns of it only now, when it was seen.
    // A development build must not stay in the list of the system.
    if !cfg!(debug_assertions)
        && let Err(e) = system::open_at_login(app.settings().open_at_login)
    {
        eprintln!("opening at login: {e}");
    }
    app.changed();
    let app = app.inner().clone();
    std::thread::spawn(move || app.count());
}

#[tauri::command(async)]
fn story(app: Shared) {
    app.show_story();
}

#[tauri::command(async)]
fn end_story(app: Shared, place: Value) -> Answer {
    app.set("place", place)?;
    app.finish_story();
    Ok(())
}

#[tauri::command(async)]
fn permit(app: Shared, name: Permission) {
    app.permit(name);
}

/// The screen permission counts only for an app that starts after it was given.
#[tauri::command(async)]
fn restart(app: Shared) {
    app.handle.restart();
}

#[tauri::command(async)]
fn permit_documents(app: Shared) -> Answer {
    app.permit_documents()
}

#[tauri::command(async)]
fn permit_shots(app: Shared) {
    app.permit_shots();
}

/// The person has seen every permission. What is missing stays in the settings.
#[tauri::command(async)]
fn end_permits(app: Shared) {
    app.remember("permitsSeen", true.into());
    app.changed();
}

/// macOS may ask the person once more.
#[tauri::command(async)]
fn make_default(app: Shared, pictures: bool) -> Answer {
    app.remember(if pictures { "picturesAsked" } else { "defaultAsked" }, true.into());
    let made = system::open_here(pictures);
    app.changed();
    made
}

// The updater waits for the network, which the threads of these commands must not do.
#[tauri::command]
async fn check_update(app: Shared<'_>) -> Result<&'static str, String> {
    let app = app.inner().clone();
    tauri::async_runtime::spawn_blocking(move || app.check_update_now()).await.map_err(|e| e.to_string())
}

#[tauri::command(async)]
fn install_update(app: Shared) {
    let app = app.inner().clone();
    std::thread::spawn(move || app.install_update());
}

#[tauri::command(async)]
fn choose_folder(app: Shared, kind: Kind) -> Answer {
    app.choose_folder(kind)
}

#[tauri::command(async)]
fn quit(app: Shared) {
    app.quit();
}

/// The player fills its display, or goes back to its place.
#[tauri::command(async)]
fn full_screen(window: tauri::WebviewWindow, on: bool) -> Answer {
    #[cfg(target_os = "macos")]
    {
        let shown = window.clone();
        window
            .run_on_main_thread(move || {
                if let Some(window) = native(&shown.as_ref().window()) {
                    boncuk_host::view::fill_display(&window, on);
                }
            })
            .map_err(|e| e.to_string())
    }
    #[cfg(not(target_os = "macos"))]
    window.set_fullscreen(on).map_err(|e| e.to_string())
}

#[cfg(target_os = "macos")]
fn native(window: &tauri::Window) -> Option<objc2::rc::Retained<objc2_app_kit::NSWindow>> {
    // SAFETY: the pointer is the window itself, which Tauri keeps while it hands it out.
    unsafe { objc2::rc::Retained::retain(window.ns_window().ok()?.cast()) }
}

/// Runs on the main thread, as every event of a window does.
#[allow(unused_variables)]
pub fn window_focused(window: &tauri::Window, focused: bool) {
    #[cfg(target_os = "macos")]
    if window.label() == "player"
        && let Some(window) = native(window)
    {
        boncuk_host::view::keep_in_front(&window, focused);
    }
}

pub fn window_closed(window: &tauri::Window) {
    if window.label() == "player" {
        let _ = window.emit("library", ());
    }
}
