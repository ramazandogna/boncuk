//! Drives a development build from outside, to try the real app without a person at
//! the mouse. It is not part of a release build.
//!
//! `BONCUK_TRIAL` names a folder. Lines written to its file `in` are run, and the
//! answers are added to `out`. Settings and recordings stay in that folder too.
//! `scripts/trial.sh` is the other end.

use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::mpsc;
use std::time::Duration;

use boncuk_host::view::{flip, pretend_pointer};
use objc2::rc::Retained;
use objc2::{AnyThread, DefinedClass, define_class, msg_send};
use objc2_app_kit::{NSApplication, NSEvent, NSEventModifierFlags, NSEventType, NSPasteboard, NSView};
use objc2_foundation::{NSArray, NSObject, NSPoint, NSProcessInfo, NSString, NSURL};
use tauri::Manager;

use crate::app::App;
use crate::stage::{ask_stage, on_stage};

pub fn folder() -> Option<PathBuf> {
    std::env::var_os("BONCUK_TRIAL").map(PathBuf::from)
}

pub fn start(app: &Arc<App>) {
    let Some(folder) = folder() else { return };
    let app = app.clone();
    std::thread::spawn(move || {
        loop {
            std::thread::sleep(Duration::from_millis(50));
            let taken = folder.join("taken");
            if std::fs::rename(folder.join("in"), &taken).is_err() {
                continue;
            }
            for line in std::fs::read_to_string(&taken).unwrap_or_default().lines() {
                let answer = run(&app, line).unwrap_or_else(|| "?".into());
                add(&folder.join("out"), &answer);
            }
        }
    });
}

fn add(path: &Path, line: &str) {
    if let Ok(mut file) = std::fs::File::options().create(true).append(true).open(path) {
        let _ = writeln!(file, "{line}");
    }
}

fn run(app: &Arc<App>, line: &str) -> Option<String> {
    let (name, rest) = line.split_once(' ').unwrap_or((line, ""));
    match name {
        "toggle" => app.toggle_panel(),
        "tuck" => app.tuck(true),
        "icon" => app.open_from_icon(),
        "record" => app.record_from_anywhere(),
        // Stays open until somebody clicks, or `trial.sh stop`.
        "menu" => on_stage(&app.handle, |stage| stage.show_menu()),
        "clipboard" => app.open_clipboard(),
        "wait" => std::thread::sleep(Duration::from_millis(rest.parse().ok()?)),
        "drop" => app.open_player(rest.into()),
        // fall <path>: a file from Finder comes over the panel and is let go
        "fall" => {
            let (tx, rx) = mpsc::channel();
            let path = rest.to_owned();
            let sent = app.handle.get_webview_window("panel")?.with_webview(move |web| {
                let _ = tx.send(fall(unsafe { &*web.inner().cast::<NSView>() }, &path));
            });
            sent.ok()?;
            return rx.recv_timeout(Duration::from_secs(5)).ok();
        }
        // js <window> <expression>
        "js" => {
            let (label, code) = rest.split_once(' ')?;
            let (tx, rx) = mpsc::channel();
            let sent = app.handle.get_webview_window(label)?.eval_with_callback(code, move |value| {
                let _ = tx.send(value);
            });
            sent.ok()?;
            return rx.recv_timeout(Duration::from_secs(5)).ok();
        }
        // The pointer is there now, for the bead.
        "look" => {
            let (x, y) = rest.split_once(' ')?;
            let at = NSPoint::new(x.parse().ok()?, y.parse().ok()?);
            on_stage(&app.handle, move |stage| {
                pretend_pointer(Some(at));
                stage.bead.look(at);
            });
        }
        // mouse down|drag|up <x> <y>, in points from the top left of the main display
        "mouse" => {
            let mut words = rest.split(' ');
            let kind = match words.next()? {
                "down" => NSEventType::LeftMouseDown,
                "drag" => NSEventType::LeftMouseDragged,
                "up" => NSEventType::LeftMouseUp,
                _ => return None,
            };
            let (x, y): (f64, f64) = (words.next()?.parse().ok()?, words.next()?.parse().ok()?);
            return ask_stage(&app.handle, move |stage| mouse(stage.main_thread(), kind, x, y));
        }
        // key <code> <characters>: to the window with the keys, like a real keyboard
        "key" => {
            let (code, text) = rest.split_once(' ')?;
            let (code, text) = (code.parse().ok()?, text.to_owned());
            return ask_stage(&app.handle, move |stage| key(stage.main_thread(), code, &text));
        }
        // Boncuk is not the active app, as after a click elsewhere.
        "rest" => on_stage(&app.handle, |stage| NSApplication::sharedApplication(stage.main_thread()).deactivate()),
        "windows" => {
            let pages: Vec<_> = app.handle.webview_windows().into_keys().collect();
            let shown = ask_stage(&app.handle, |stage| windows(stage.main_thread()))?;
            return Some(format!("pages {}; {shown}", pages.join(" ")));
        }
        _ => return None,
    }
    Some("ok".into())
}

define_class!(
    /// As much of a drag as a web view asks for.
    // SAFETY: NSObject may be subclassed, and there is no Drop.
    #[unsafe(super(NSObject))]
    #[ivars = Retained<NSPasteboard>]
    struct Falling;

    impl Falling {
        #[unsafe(method_id(draggingPasteboard))]
        fn pasteboard(&self) -> Retained<NSPasteboard> {
            self.ivars().clone()
        }

        #[unsafe(method(draggingLocation))]
        fn location(&self) -> NSPoint {
            NSPoint::new(200.0, 200.0)
        }
    }
);

fn fall(web: &NSView, path: &str) -> String {
    let board = NSPasteboard::pasteboardWithUniqueName();
    board.clearContents();
    let url = NSURL::fileURLWithPath(&NSString::from_str(path));
    let item: Retained<NSArray<_>> = NSArray::from_retained_slice(&[objc2::runtime::ProtocolObject::from_retained(url)]);
    board.writeObjects(&item);
    let drag: Retained<Falling> = unsafe { msg_send![super(Falling::alloc().set_ivars(board)), init] };
    let (over, taken): (usize, bool) =
        unsafe { (msg_send![web, draggingEntered: &*drag], msg_send![web, performDragOperation: &*drag]) };
    let takes_files = web.registeredDraggedTypes().iter().any(|t| t.to_string().contains("file"));
    format!("over {over} taken {taken} files {takes_files}")
}

fn windows(mtm: objc2::MainThreadMarker) -> String {
    let app = NSApplication::sharedApplication(mtm);
    let front = app.isActive();
    let all = app.windows();
    let list = all.iter().filter(|w| w.isVisible()).map(|w| {
        let f = w.frame();
        let top = flip(mtm, f);
        let (x, y) = (top.origin.x, top.origin.y);
        format!(
            "{} [{x:.0} {y:.0} {:.0}x{:.0}] level {} key {}",
            w.class().name().to_string_lossy(),
            f.size.width,
            f.size.height,
            w.level(),
            w.isKeyWindow()
        )
    });
    format!("active {front}; {}", list.collect::<Vec<_>>().join("; "))
}

fn key(mtm: objc2::MainThreadMarker, code: u16, text: &str) -> String {
    let app = NSApplication::sharedApplication(mtm);
    let Some(window) = app.keyWindow() else { return "nobody has the keys".into() };
    // A real keyboard marks its arrows like this.
    let flags = match text {
        "down" | "up" => NSEventModifierFlags::NumericPad | NSEventModifierFlags::Function,
        _ => NSEventModifierFlags::empty(),
    };
    let text = NSString::from_str(match text {
        "down" => "\u{f701}",
        "up" => "\u{f700}",
        "enter" => "\r",
        "escape" => "\u{1b}",
        other => other,
    });
    for kind in [NSEventType::KeyDown, NSEventType::KeyUp] {
        let event = NSEvent::keyEventWithType_location_modifierFlags_timestamp_windowNumber_context_characters_charactersIgnoringModifiers_isARepeat_keyCode(
            kind,
            NSPoint::new(0.0, 0.0),
            flags,
            NSProcessInfo::processInfo().systemUptime(),
            window.windowNumber(),
            None,
            &text,
            &text,
            false,
            code,
        );
        if let Some(event) = event {
            app.postEvent_atStart(&event, false);
        }
    }
    window.class().name().to_string_lossy().into_owned()
}

/// Sends the event to the window that a real mouse would reach.
fn mouse(mtm: objc2::MainThreadMarker, kind: NSEventType, x: f64, y: f64) -> String {
    thread_local!(static HELD: std::cell::Cell<isize> = const { std::cell::Cell::new(0) });
    let app = NSApplication::sharedApplication(mtm);
    let one = flip(mtm, objc2_foundation::NSRect::new(NSPoint::new(x, y), objc2_foundation::NSSize::new(0.0, 0.0)));
    let point = one.origin;
    if kind == NSEventType::LeftMouseDown {
        HELD.set(objc2_app_kit::NSWindow::windowNumberAtPoint_belowWindowWithWindowNumber(point, 0, mtm));
    }
    let Some(window) = app.windowWithWindowNumber(HELD.get()) else { return "another app is there".into() };
    pretend_pointer(Some(NSPoint::new(x, y)));
    let place = window.convertPointFromScreen(point);
    let time = NSProcessInfo::processInfo().systemUptime();
    let event = NSEvent::mouseEventWithType_location_modifierFlags_timestamp_windowNumber_context_eventNumber_clickCount_pressure(
        kind,
        place,
        NSEventModifierFlags::empty(),
        time,
        window.windowNumber(),
        None,
        0,
        1,
        1.0,
    );
    if let Some(event) = event {
        app.postEvent_atStart(&event, false);
    }
    window.class().name().to_string_lossy().into_owned()
}
