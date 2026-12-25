//! Everything that lives on the main thread: the bead, the panel and the windows
//! around a recording. Other threads reach it with `on_stage` or `ask_stage`.

use std::cell::{Cell, RefCell};
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::mpsc;

use boncuk_core::settings::{BeadSize, Place, Settings, Sounds};
use boncuk_core::words::Tongue;
use boncuk_mac::bead::{Bead, Hang};
use boncuk_mac::capture::Target;
use boncuk_mac::host::Host;
use boncuk_mac::menu::MenuIcon;
use boncuk_mac::overlay::{Overlays, Which};
use boncuk_mac::picker::Picker;
use boncuk_mac::view::{Desk, pointer, rect};
use boncuk_mac::watch::{Seen, Watch};
use boncuk_mac::{bead, overlay, system};
use objc2::MainThreadMarker;
use objc2::rc::Retained;
use objc2_app_kit::NSView;
use objc2_foundation::NSPoint;
use tauri::{AppHandle, Emitter, WebviewUrl, WebviewWindowBuilder};

use crate::app::App;

/// Clear room around the page, for shadows. Also in `ui/src/panel.css`.
const AROUND: f64 = 24.0;
const PANEL: f64 = 344.0;
/// Between the bead and the panel.
const GAP: f64 = 13.0;
const STORY: Hang = Hang { x: 0.0, cord: 70.0, size: 1.5 };

thread_local! {
    static STAGE: RefCell<Option<Rc<Stage>>> = const { RefCell::new(None) };
}

pub struct Stage {
    mtm: MainThreadMarker,
    handle: AppHandle,
    pub bead: Rc<Bead>,
    pub overlays: Rc<Overlays>,
    host: RefCell<Option<Host>>,
    pub picker: RefCell<Option<Rc<Picker>>>,
    desk: Cell<Desk>,
    place: Cell<(Place, BeadSize)>,
    /// The bead as an icon in the menu bar, while it is put away.
    icon: RefCell<Option<MenuIcon>>,
    breeze: Cell<bool>,
    _watch: Watch,
    /// The display being recorded, where camera and picture belong.
    filmed: Cell<Option<u32>>,
    /// The panel was called to the pointer, away from the bead.
    called: Cell<bool>,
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

impl Stage {
    pub fn build(handle: &AppHandle, settings: &Settings) -> Result<(), String> {
        let mtm = MainThreadMarker::new().ok_or("setup runs on the main thread")?;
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
            Seen::Pointer(at) => eye.look(at),
            Seen::Outside => outside.clicked_outside(),
        });
        let stage = Rc::new(Self {
            mtm,
            handle: handle.clone(),
            bead,
            overlays,
            host: RefCell::default(),
            picker: RefCell::default(),
            desk: Cell::new(desk),
            place: Cell::new((settings.place, settings.bead_size)),
            icon: RefCell::default(),
            breeze: Cell::default(),
            _watch: watch,
            filmed: Cell::default(),
            called: Cell::default(),
            story: Cell::new(story),
            width: Cell::new(PANEL),
        });
        stage.apply(settings);
        STAGE.with_borrow_mut(|s| *s = Some(stage));
        Ok(())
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
        self.show_icon(settings.tucked && !self.story.get(), tongue.tucked());
    }

    /// Either the bead hangs on the screen, or its icon is in the menu bar.
    fn show_icon(&self, tucked: bool, label: &str) {
        let mut icon = self.icon.borrow_mut();
        if tucked && icon.is_none() {
            let app = App::of(&self.handle);
            *icon = Some(MenuIcon::new(
                self.mtm,
                label,
                move || app.tuck(false),
                || STAGE.with_borrow(|s| s.clone()).iter().for_each(|s| s.show_menu()),
            ));
        } else if !tucked {
            icon.take();
        }
        self.bead.set_shown(!tucked);
    }

    /// The menu of the right button, on the bead and on its icon.
    pub fn show_menu(&self) {
        let app = App::of(&self.handle);
        let (settings, tongue) = (app.settings(), crate::app::tongue(&app.settings()));
        let place = if settings.tucked { tongue.hang() } else { tongue.tuck() };
        let items = [
            Some(tongue.open_panel()),
            Some(tongue.clipboard()),
            Some(tongue.settings()),
            None,
            Some(place),
            None,
            Some(tongue.quit()),
        ];
        let chosen = boncuk_mac::menu::choose(self.mtm, &items);
        std::thread::spawn(move || match chosen {
            Some(0) => app.show_panel(),
            Some(1) => app.open_clipboard(),
            Some(2) => app.open_settings(None),
            Some(4) => app.tuck(!settings.tucked),
            Some(6) => app.quit(),
            _ => {}
        });
    }

    /// The red pupil, on the glass or on the icon.
    pub fn set_live(&self, live: bool) {
        self.bead.set_live(live);
        if let Some(icon) = &*self.icon.borrow() {
            icon.set_live(live);
        }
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
            self.show_icon(false, "");
        }
        self.story.set(on);
        self.settle();
    }

    /// Takes camera and picture to the display that is recorded, or back. Returns it.
    pub fn film(&self, target: Option<Target>) -> Desk {
        let desk = target.and_then(|target| match target {
            Target::Display(id) => Desk::with_id(self.mtm, id),
            Target::Region(r) | Target::Window { frame: r, .. } => {
                Desk::at(self.mtm, NSPoint::new(r.origin.x + r.size.width / 2.0, r.origin.y + r.size.height / 2.0))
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
        let icon = self.icon.borrow().as_ref().and_then(MenuIcon::place);
        let (x, top) = if self.story.get() {
            (desk.frame.size.width / 2.0, 250.0)
        } else if self.called.get() {
            desk = Desk::at(self.mtm, pointer(self.mtm)).unwrap_or(desk);
            (desk.frame.size.width / 2.0, desk.frame.size.height * 0.2)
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

    pub fn is_open(&self) -> bool {
        self.host.borrow().as_ref().is_some_and(Host::is_open)
    }

    /// Opens the panel in the middle of the display with the pointer, or closes it when
    /// it is already there. `None` when it was open at its usual place.
    pub fn call_panel(&self) -> Option<bool> {
        if !self.is_open() {
            self.called.set(true);
            self.open_panel();
            return Some(true);
        }
        self.called.get().then(|| {
            self.close_panel();
            false
        })
    }

    /// While macOS asks for something, its windows must not end up under the panel.
    pub fn yield_front(&self, yields: bool) {
        if let Some(host) = &*self.host.borrow() {
            host.yield_front(yields);
        }
    }

    /// The web view is made the first time the panel is opened.
    pub fn open_panel(&self) {
        if self.host.borrow().is_none() {
            match self.make_host() {
                Ok(host) => *self.host.borrow_mut() = Some(host),
                Err(e) => return eprintln!("the panel could not be opened: {e}"),
            }
        }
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
        self.overlays.deselect();
        self.called.set(false);
        if let Some(host) = &*self.host.borrow() {
            host.close();
        }
        self.bead.set_wall(None);
    }

    fn make_host(&self) -> tauri::Result<Host> {
        let window = WebviewWindowBuilder::new(&self.handle, "panel", WebviewUrl::App("index.html?view=panel".into()))
            .visible(false)
            .decorations(false)
            .transparent(true)
            .shadow(false)
            .accept_first_mouse(true)
            .inner_size(PANEL + AROUND * 2.0, 480.0)
            .build()?;
        let (tx, rx) = mpsc::channel();
        window.with_webview(move |web| {
            // On the main thread with_webview runs at once.
            let _ = tx.send(web.inner() as usize);
        })?;
        let web = rx.recv().map_err(|e| tauri::Error::Io(std::io::Error::other(e)))?;
        // SAFETY: this is the WKWebView, a view that the window keeps alive.
        let web: Retained<NSView> = unsafe { Retained::retain(web as *mut NSView) }.expect("the web view exists");
        Ok(Host::new(self.mtm, web, PANEL + AROUND * 2.0))
    }

    pub fn layout(&self, width: f64, height: f64, panes: Vec<boncuk_mac::host::Pane>) {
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

    /// macOS shows its own window for choosing a file.
    pub fn is_choosing_file(&self) -> bool {
        objc2_app_kit::NSApplication::sharedApplication(self.mtm).modalWindow().is_some()
    }

    pub fn choose_file(&self, only_pictures: bool) -> Option<PathBuf> {
        overlay::choose_file(self.mtm, only_pictures)
    }

    pub fn choose_folder(&self, now: &Path, tongue: Tongue) -> Option<PathBuf> {
        overlay::choose_folder(self.mtm, now, tongue.choose())
    }

    pub fn choose_place(&self, file: &Path, tongue: Tongue) -> Option<PathBuf> {
        overlay::choose_place(self.mtm, file, tongue.save_where(), tongue.save())
    }

    pub fn main_thread(&self) -> MainThreadMarker {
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
