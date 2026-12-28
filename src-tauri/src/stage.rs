//! Everything that lives on the main thread: the bead, the panel and the windows
//! around a recording. Other threads reach it with `on_stage` or `ask_stage`.

use std::cell::{Cell, RefCell};
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::mpsc;

use boncuk_core::settings::{BeadSize, Place, Settings, Sounds};
use boncuk_core::words::Tongue;
use boncuk_host::bead::{Bead, Hang};
use boncuk_host::capture::Target;
use boncuk_host::drag::{self, Load};
use boncuk_host::host::Host;
use boncuk_host::menu::MenuIcon;
use boncuk_host::overlay::{Overlays, Which};
use boncuk_host::picker::Picker;
use boncuk_host::view::{Desk, Main, Point, after, holds, pointer, rect};
use boncuk_host::watch::{self, Seen, Watch};
use boncuk_host::{bead, overlay, system};
use tauri::{AppHandle, Emitter, WebviewUrl, WebviewWindowBuilder};

use crate::app::{App, Section};
use crate::queue::Hint;

/// Clear room around the page, for shadows. Also in `ui/src/panel.css`.
const AROUND: f64 = 24.0;
const PANEL: f64 = 380.0;
/// The window of the clipboard. Also in `ui/src/style.css`.
const CLIPS: (f64, f64) = (760.0, 480.0);
/// Between the bead and the panel.
const GAP: f64 = 13.0;
const STORY: Hang = Hang { x: 0.0, cord: 70.0, size: 1.5 };

thread_local! {
    static STAGE: RefCell<Option<Rc<Stage>>> = const { RefCell::new(None) };
}

pub struct Stage {
    mtm: Main,
    handle: AppHandle,
    pub bead: Rc<Bead>,
    pub overlays: Rc<Overlays>,
    host: RefCell<Option<Host>>,
    /// The panel shows only this, and has no keys.
    hint: RefCell<Option<Hint>>,
    pub picker: RefCell<Option<Rc<Picker>>>,
    /// The clipboard, a window of its own.
    clips: RefCell<Option<Host>>,
    /// While the clipboard history is on. Windows copies its pictures by itself.
    #[cfg(target_os = "macos")]
    screenshots: RefCell<Option<boncuk_host::screenshots::Screenshots>>,
    desk: Cell<Desk>,
    place: Cell<(Place, BeadSize)>,
    /// The bead as an icon in the menu bar. It is always there.
    icon: MenuIcon,
    /// The bead is put away, and only its icon is there.
    tucked: Cell<bool>,
    breeze: Cell<bool>,
    /// The pointer is over something to press, in the panel or the clipboard.
    hand: Cell<bool>,
    _watch: Watch,
    /// The display being recorded, where camera and picture belong.
    filmed: Cell<Option<u32>>,
    story: Cell<bool>,
    width: Cell<f64>,
}

/// Runs on the main thread, some time soon.
pub fn on_stage(handle: &AppHandle, work: impl FnOnce(&Rc<Stage>) + Send + 'static) {
    let _ = handle.run_on_main_thread(move || {
        let stage = STAGE.with_borrow(|s| s.clone());
        if let Some(stage) = stage {
            work(&stage);
        }
    });
}

/// Runs on the main thread and waits for the answer. Never call it with a lock held
/// or from the main thread itself.
pub fn ask_stage<T: Send + 'static>(handle: &AppHandle, work: impl FnOnce(&Rc<Stage>) -> T + Send + 'static) -> Option<T> {
    let (tx, rx) = mpsc::channel();
    on_stage(handle, move |stage| {
        let _ = tx.send(work(stage));
    });
    rx.recv().ok()
}

/// Lets the person choose in a window of the system, and waits for the answer. The main
/// thread stays free. There is one such window at a time.
pub fn ask_person(handle: &AppHandle, work: impl FnOnce(&Rc<Stage>, overlay::Reply) + Send + 'static) -> Option<PathBuf> {
    let (tx, rx) = mpsc::channel();
    on_stage(handle, move |stage| {
        if !stage.is_choosing_file() {
            work(stage, Box::new(move |path| drop(tx.send(path))));
        }
    });
    let chosen = rx.recv().ok().flatten();
    *App::of(handle).answered.lock().unwrap() = Some(std::time::Instant::now());
    chosen
}

impl Stage {
    pub fn build(handle: &AppHandle, settings: &Settings) -> Result<(), String> {
        let mtm = Main::new().ok_or("setup runs on the main thread")?;
        let desk = Desk::find(mtm).ok_or("no display")?;
        let story = !settings.story_seen;
        let hang =
            if story { Hang { x: desk.frame.size.width / 2.0, ..STORY } } else { hang(desk, settings.place, settings.bead_size) };

        let app = App::of(handle);
        let (click, drop, knock, tuck) = (app.clone(), app.clone(), app.clone(), app.clone());
        let bead = Bead::new(
            mtm,
            desk,
            hang,
            bead::Events {
                click: Box::new(move || click.toggle_panel()),
                drop: Box::new(move |path| drop.open_player(path)),
                knock: Box::new(move |volume| knock.sound("carp", volume)),
                tuck: Box::new(move || tuck.tuck(true)),
                menu: Box::new(|| STAGE.with_borrow(|s| s.clone()).iter().for_each(|s| s.show_menu())),
            },
        );
        let (moved, shape, grid, choose, snapped, key) =
            (app.clone(), app.clone(), app.clone(), app.clone(), app.clone(), handle.clone());
        let overlays = Overlays::new(
            mtm,
            desk,
            overlay::Events {
                moved: Box::new(move |which, spot| {
                    let name = if which == Which::Camera { "cameraSpot" } else { "pictureSpot" };
                    moved.remember(name, serde_json::json!(spot));
                }),
                shape: Box::new(move |s| shape.remember("shape", serde_json::json!(s))),
                grid: Box::new(move |on| grid.remember("grid", on.into())),
                choose_picture: Box::new(move || {
                    let app = choose.clone();
                    std::thread::spawn(move || app.choose_picture());
                }),
                snapped: Box::new(move || {
                    system::tap();
                    snapped.sound("sec", 0.6);
                }),
                key: Box::new(move |text| {
                    on_stage(&key, |stage| stage.take_keys());
                    let _ = key.emit("key", text);
                }),
            },
        );
        overlays.set_spot(Which::Camera, settings.camera_spot);
        overlays.set_spot(Which::Picture, settings.picture_spot);
        let (eye, outside) = (bead.clone(), app.clone());
        let watch = Watch::new(mtm, move |seen| match seen {
            Seen::Pointer(at) => {
                eye.look(at);
                STAGE.with_borrow(|s| s.clone()).iter().for_each(|s| s.show_hand());
            }
            Seen::Outside => outside.went_elsewhere(false),
            Seen::Front => {
                on_stage(&outside.handle, |stage| {
                    stage.make_room();
                    #[cfg(target_os = "macos")]
                    stage.watch_screenshots(App::of(&stage.handle).settings().clipboard);
                });
                outside.went_elsewhere(true);
            }
        });
        let press = app.clone();
        let icon = MenuIcon::new(
            mtm,
            crate::app::tongue(settings).bead(),
            move || press.open_from_icon(),
            || STAGE.with_borrow(|s| s.clone()).iter().for_each(|s| s.show_menu()),
        );
        let stage = Rc::new(Self {
            mtm,
            handle: handle.clone(),
            bead,
            overlays,
            host: RefCell::default(),
            hint: RefCell::default(),
            picker: RefCell::default(),
            clips: RefCell::default(),
            #[cfg(target_os = "macos")]
            screenshots: RefCell::default(),
            desk: Cell::new(desk),
            place: Cell::new((settings.place, settings.bead_size)),
            icon,
            tucked: Cell::default(),
            breeze: Cell::default(),
            hand: Cell::default(),
            _watch: watch,
            filmed: Cell::default(),
            story: Cell::new(story),
            width: Cell::new(PANEL),
        });
        stage.apply(settings);
        // Something may fill the display already.
        stage.make_room();
        STAGE.with_borrow_mut(|s| *s = Some(stage));
        Ok(())
    }

    pub fn set_hand(&self, on: bool) {
        self.hand.set(on);
        overlay::point(self.mtm, on);
    }

    /// Again and again: the app in front sets its own pointer too.
    fn show_hand(&self) {
        if self.hand.get() {
            if self.is_open() || self.has_clips() { overlay::point(self.mtm, true) } else { self.hand.set(false) }
        }
    }

    /// The bead steps back while another app fills its display.
    fn make_room(self: &Rc<Self>) {
        self.look_around();
        // A space of its own is still sliding in now.
        let me = Rc::downgrade(self);
        after(std::time::Duration::from_millis(900), move || me.upgrade().iter().for_each(|stage| stage.look_around()));
    }

    fn look_around(&self) {
        if let Some(covered) = watch::is_covered(self.desk.get().frame) {
            self.bead.set_faint(covered);
        }
    }

    /// Everything on the main thread that follows a setting.
    pub fn apply(&self, settings: &Settings) {
        let tongue = crate::app::tongue(settings);
        self.bead.set_label(tongue.bead());
        self.overlays.set_words(tongue);
        self.overlays.set_shape(settings.shape);
        self.overlays.set_grid(settings.grid);
        self.bead.set_follows(settings.follow_pointer);
        if self.breeze.replace(settings.breeze) != settings.breeze {
            self.bead.set_breeze(settings.breeze);
        }
        let place = (settings.place, settings.bead_size);
        if self.place.replace(place) != place && !self.story.get() {
            self.settle();
        }
        self.put_away(settings.tucked && !self.story.get());
        #[cfg(target_os = "macos")]
        self.watch_screenshots(settings.clipboard);
    }

    /// Follows the folder too, which the person can change at any time.
    #[cfg(target_os = "macos")]
    fn watch_screenshots(&self, on: bool) {
        use boncuk_host::screenshots::{Screenshots, folder};
        #[cfg(debug_assertions)]
        let folder = || crate::trial::folder().map(|trial| trial.join("shots")).or_else(folder);
        let wanted = on.then(folder).flatten();
        let mut ears = self.screenshots.borrow_mut();
        if ears.as_ref().map(Screenshots::folder) != wanted.as_deref() {
            let app = App::of(&self.handle);
            *ears = wanted.and_then(|folder| Screenshots::new(folder, move |path| app.keep_screenshot(path)));
        }
    }

    fn put_away(&self, tucked: bool) {
        self.tucked.set(tucked);
        self.bead.set_shown(!tucked);
    }

    /// The menu of the right button, on the bead and on its icon.
    pub fn show_menu(&self) {
        let app = App::of(&self.handle);
        let (settings, tongue) = (app.settings(), crate::app::tongue(&app.settings()));
        let place = if settings.tucked { tongue.hang() } else { tongue.tuck() };
        let silent = settings.sounds == Sounds::Off;
        let mut items = vec![
            Some(tongue.open_panel()),
            Some(tongue.clipboard()),
            Some(tongue.settings()),
            None,
            Some(place),
            Some(if silent { tongue.unmute() } else { tongue.mute() }),
            None,
            Some(tongue.quit()),
        ];
        if app.has_update() && !settings.auto_update {
            items.extend([None, Some(tongue.update())]);
        }
        let chosen = boncuk_host::menu::choose(self.mtm, &items);
        std::thread::spawn(move || match chosen {
            Some(0) if !app.is_open() => app.open_from_icon(),
            Some(1) => app.open_clipboard(),
            Some(2) => app.open_settings(None),
            Some(4) => app.tuck(!settings.tucked),
            Some(5) => app.remember("sounds", serde_json::json!(if silent { Sounds::default() } else { Sounds::Off })),
            Some(7) => app.quit(),
            // The settings show how it goes.
            Some(9) => {
                app.open_settings(Some(Section::About));
                app.install_update();
            }
            _ => {}
        });
    }

    /// The red pupil, on the glass and on the icon.
    pub fn set_live(&self, live: bool) {
        self.bead.set_live(live);
        self.icon.set_live(live);
    }

    pub fn desk(&self) -> Desk {
        self.desk.get()
    }

    /// Looks where the bead belongs now. Displays come and go.
    pub fn settle(&self) {
        let Some(desk) = Desk::find(self.mtm) else { return };
        self.desk.set(desk);
        let story = Hang { x: desk.frame.size.width / 2.0, ..STORY };
        self.bead.hang(desk, if self.story.get() { story } else { self.hang(desk) });
        let filmed = self.filmed.get().and_then(|id| Desk::with_id(self.mtm, id));
        self.overlays.set_desk(filmed.unwrap_or(desk));
        self.place_panel();
    }

    fn hang(&self, desk: Desk) -> Hang {
        let (place, size) = self.place.get();
        hang(desk, place, size)
    }

    pub fn is_story(&self) -> bool {
        self.story.get()
    }

    pub fn set_story(&self, on: bool) {
        if on {
            self.put_away(false);
        }
        self.story.set(on);
        self.settle();
    }

    /// Takes camera and picture to the display that is recorded, or back. Returns it.
    pub fn film(&self, target: Option<Target>) -> Desk {
        let desk = target.and_then(|target| match target {
            Target::Display(id) => Desk::with_id(self.mtm, id),
            Target::Region(r) | Target::Window { frame: r, .. } => {
                Desk::at(self.mtm, Point::new(r.origin.x + r.size.width / 2.0, r.origin.y + r.size.height / 2.0))
            }
        });
        self.filmed.set(desk.map(|d| d.id));
        let desk = desk.unwrap_or(self.desk.get());
        self.overlays.set_desk(desk);
        desk
    }

    fn place_panel(&self) {
        let host = self.host.borrow();
        let Some(host) = &*host else { return };
        let mut desk = self.desk.get();
        let width = self.width.get();
        let icon = if self.tucked.get() { self.icon.place() } else { None };
        let (x, top) = if self.story.get() {
            (desk.frame.size.width / 2.0, 250.0)
        } else if let Some(at) = icon {
            desk = Desk::at(self.mtm, at).unwrap_or(desk);
            (at.x - desk.frame.origin.x, 8.0)
        } else {
            (self.hang(desk).x, self.hang(desk).bottom() + GAP)
        };
        let half = width / 2.0;
        let x = x.min(desk.frame.size.width - half - 16.0).max(half + 16.0) - half;
        host.move_to(desk.frame.origin.x + x - AROUND, desk.frame.origin.y + desk.bar + top - AROUND);
        self.set_wall(host);
    }

    fn set_wall(&self, host: &Host) {
        let (desk, page) = (self.desk.get(), host.frame());
        self.bead.set_wall(host.is_open().then(|| {
            rect(
                page.origin.x - desk.frame.origin.x + AROUND,
                page.origin.y - desk.frame.origin.y - desk.bar + AROUND,
                page.size.width - AROUND * 2.0,
                page.size.height - AROUND * 2.0,
            )
        }));
    }

    /// The whole panel, not only a message.
    pub fn is_open(&self) -> bool {
        self.hint.borrow().is_none() && self.host.borrow().as_ref().is_some_and(Host::is_open)
    }

    pub fn has_clips(&self) -> bool {
        self.clips.borrow().as_ref().is_some_and(Host::is_open)
    }

    /// Opens the clipboard in the middle of the display with the pointer.
    pub fn open_clips(&self) {
        let (width, height) = (CLIPS.0 + AROUND * 2.0, CLIPS.1 + AROUND * 2.0);
        if self.clips.borrow().is_none() {
            match self.make_host("clips", width, height) {
                Ok(host) => *self.clips.borrow_mut() = Some(host),
                Err(e) => return eprintln!("the clipboard could not be opened: {e}"),
            }
        }
        if let Some(host) = &*self.clips.borrow() {
            let desk = Desk::at(self.mtm, pointer(self.mtm)).unwrap_or(self.desk.get());
            let (x, y) = (desk.frame.size.width - width, desk.frame.size.height - height);
            // A little above the middle, where the eyes are.
            host.move_to((desk.frame.origin.x + x / 2.0).round(), (desk.frame.origin.y + y * 0.4).round());
            host.open();
        }
        let _ = self.handle.emit("clipboard", ());
    }

    pub fn close_clips(&self) {
        if let Some(host) = &*self.clips.borrow() {
            host.close();
        }
    }

    /// The same at once, for what comes right after it in the app in front.
    pub fn leave_clips(&self) {
        if let Some(host) = &*self.clips.borrow() {
            host.close_now();
        }
    }

    pub fn layout_clips(&self, width: f64, height: f64, panes: Vec<boncuk_host::host::Pane>) {
        if let Some(host) = &*self.clips.borrow() {
            host.layout(width, height, panes);
        }
    }

    /// Something from the clipboard goes to another app by hand. The window makes way as
    /// soon as the pointer leaves it, and comes back when nobody took it.
    pub fn drag_clip(self: &Rc<Self>, load: Load) {
        let clips = self.clips.borrow();
        let Some(host) = clips.as_ref().filter(|h| h.is_open()) else { return };
        let (moving, ending) = (Rc::downgrade(self), Rc::downgrade(self));
        let away = Cell::new(false);
        let moved = move |at| {
            let Some(stage) = moving.upgrade() else { return };
            let clips = stage.clips.borrow();
            let Some(host) = &*clips else { return };
            let page = host.frame();
            let inner = page.size.width - AROUND * 2.0;
            let window = rect(page.origin.x + AROUND, page.origin.y + AROUND, inner, page.size.height - AROUND * 2.0);
            if !away.get() && !holds(window, at) {
                away.set(true);
                host.step_back(true);
            }
        };
        let ended = move |taken: bool| {
            let Some(stage) = ending.upgrade() else { return };
            if taken {
                return stage.close_clips();
            }
            if let Some(host) = &*stage.clips.borrow() {
                host.step_back(false);
            }
        };
        if drag::is_button_down() {
            drag::start(host.page(), load, moved, ended);
        }
    }

    /// While macOS asks for something, its windows must not end up under the panel.
    pub fn yield_front(&self, yields: bool) {
        if let Some(host) = &*self.host.borrow() {
            host.yield_front(yields);
        }
    }

    pub fn hint(&self) -> Option<Hint> {
        self.hint.borrow().clone()
    }

    /// Shows a message where the panel hangs. An open panel shows the same in its list,
    /// so it stays, unless the message comes `instead` of it.
    pub fn show_hint(&self, hint: Hint, instead: bool) {
        if self.story.get() || (self.is_open() && !instead) || !self.make_panel() {
            return;
        }
        self.overlays.deselect();
        *self.hint.borrow_mut() = Some(hint);
        self.settle();
        if let Some(host) = &*self.host.borrow() {
            host.open_quietly();
            self.set_wall(host);
        }
    }

    pub fn end_hint(&self) {
        if self.hint.borrow().is_some() {
            self.close_panel();
        }
    }

    /// The web view is made the first time it is needed.
    fn make_panel(&self) -> bool {
        if self.host.borrow().is_none() {
            match self.make_host("panel", PANEL + AROUND * 2.0, 480.0) {
                Ok(host) => *self.host.borrow_mut() = Some(host),
                Err(e) => eprintln!("the panel could not be opened: {e}"),
            }
        }
        self.host.borrow().is_some()
    }

    pub fn open_panel(&self) {
        if !self.make_panel() {
            return;
        }
        self.hint.take();
        // A display may have changed since the last time.
        self.settle();
        if let Some(host) = &*self.host.borrow() {
            host.yield_front(false);
            host.open();
            self.set_wall(host);
        }
        let _ = self.handle.emit("opened", ());
    }

    pub fn close_panel(&self) {
        self.hint.take();
        self.overlays.deselect();
        if let Some(host) = &*self.host.borrow() {
            host.close();
        }
        self.bead.set_wall(None);
    }

    fn make_host(&self, name: &str, width: f64, height: f64) -> tauri::Result<Host> {
        let page = WebviewUrl::App(format!("index.html?view={name}").into());
        let window = WebviewWindowBuilder::new(&self.handle, name, page)
            .title("Boncuk")
            .visible(false)
            .decorations(false)
            .transparent(true)
            .shadow(false)
            .skip_taskbar(true)
            .always_on_top(cfg!(windows))
            .accept_first_mouse(true)
            .inner_size(width, height)
            .build()?;
        #[cfg(target_os = "macos")]
        let web = {
            let (tx, rx) = mpsc::channel();
            window.with_webview(move |web| {
                // On the main thread with_webview runs at once.
                let _ = tx.send(web.inner() as usize);
            })?;
            rx.recv().map_err(|e| tauri::Error::Io(std::io::Error::other(e)))?
        };
        #[cfg(windows)]
        let web = window.hwnd()?.0 as usize;
        // SAFETY: this is the web view on macOS and the window on Windows. Both stay.
        Ok(unsafe { Host::new(self.mtm, web as *mut _, width) })
    }

    pub fn layout(&self, width: f64, height: f64, panes: Vec<boncuk_host::host::Pane>) {
        let moved = self.width.replace(width - AROUND * 2.0) != width - AROUND * 2.0;
        if let Some(host) = &*self.host.borrow() {
            host.layout(width, height, panes);
            self.set_wall(host);
        }
        if moved {
            self.place_panel();
        }
    }

    pub fn hide_panel(&self, hidden: bool) {
        if let Some(host) = &*self.host.borrow()
            && host.is_open()
        {
            host.set_hidden(hidden);
        }
    }

    pub fn take_keys(&self) {
        if let Some(host) = &*self.host.borrow() {
            host.take_keys();
        }
    }

    /// Plays an interface sound. Returns how long it lasts.
    pub fn play(&self, name: &str, volume: f32, sounds: Sounds) -> std::time::Duration {
        let level = match sounds {
            Sounds::Off => return std::time::Duration::ZERO,
            Sounds::Quiet => 0.55,
            Sounds::Normal => 1.0,
        };
        match SOUNDS.iter().find(|s| s.0 == name) {
            Some((name, data)) => system::play(self.mtm, name, data, volume * level),
            None => std::time::Duration::ZERO,
        }
    }

    /// The system shows its own window for choosing a file.
    pub fn is_choosing_file(&self) -> bool {
        overlay::is_choosing(self.mtm)
    }

    pub fn choose_file(&self, only_pictures: bool, reply: overlay::Reply) {
        overlay::choose_file(self.mtm, only_pictures, reply)
    }

    pub fn choose_folder(&self, now: &Path, tongue: Tongue, reply: overlay::Reply) {
        overlay::choose_folder(self.mtm, now, tongue.choose(), reply)
    }

    pub fn choose_place(&self, file: &Path, tongue: Tongue, reply: overlay::Reply) {
        overlay::choose_place(self.mtm, file, tongue.save_where(), tongue.save(), reply)
    }

    pub fn main_thread(&self) -> Main {
        self.mtm
    }
}

fn hang(desk: Desk, place: Place, size: BeadSize) -> Hang {
    let width = desk.frame.size.width;
    let side = (width * 0.18).max(120.0);
    let x = match place {
        Place::Notch => width / 2.0,
        Place::Left => side,
        Place::Right => width - side,
    };
    // Without a notch there is nothing in the middle to hang from.
    let x = if place == Place::Notch && !desk.notch { width - side } else { x };
    Hang::new(x, size)
}

static SOUNDS: [(&str, &[u8]); 9] = [
    ("ac", include_bytes!("../../design/prototype/s/ac.wav")),
    ("kapa", include_bytes!("../../design/prototype/s/kapa.wav")),
    ("tik", include_bytes!("../../design/prototype/s/tik.wav")),
    ("sec", include_bytes!("../../design/prototype/s/sec.wav")),
    ("basla", include_bytes!("../../design/prototype/s/basla.wav")),
    ("dur", include_bytes!("../../design/prototype/s/dur.wav")),
    ("at", include_bytes!("../../design/prototype/s/at.wav")),
    ("bitti", include_bytes!("../../design/prototype/s/bitti.wav")),
    ("carp", include_bytes!("../../design/prototype/s/carp.wav")),
];
