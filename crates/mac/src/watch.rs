//! Tells where the pointer goes, on the whole screen, and which app is in front. macOS
//! calls us when something happens, so this costs nothing while the mouse is still. It
//! needs no permission, because it never sees a key.

use std::ptr::NonNull;
use std::rc::Rc;

use block2::RcBlock;
use objc2::MainThreadMarker;
use objc2::rc::Retained;
use objc2::runtime::{AnyObject, ProtocolObject};
use objc2_app_kit::{
    NSApplicationActivationPolicy, NSEvent, NSEventMask, NSEventType, NSRunningApplication, NSWindow, NSWorkspace,
    NSWorkspaceActiveSpaceDidChangeNotification, NSWorkspaceDidActivateApplicationNotification,
};
use objc2_core_foundation::{CFArray, CFDictionary, CFNumber, CFRetained, CFString, CGPoint, CGRect};
use objc2_core_graphics::{
    CGRectMakeWithDictionaryRepresentation, CGWindowLevelForKey, CGWindowLevelKey, CGWindowListCopyWindowInfo,
    CGWindowListOption, kCGWindowBounds, kCGWindowLayer, kCGWindowOwnerPID,
};
use objc2_foundation::{NSNotification, NSObjectProtocol};

use crate::view::pointer;

pub enum Seen {
    Pointer(CGPoint),
    /// Something that is not ours was clicked.
    Outside,
    /// Another app came to the front, or another space.
    Front,
}

/// Whose window it is, as far as it matters to us.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Whose {
    /// Finder, where people fetch a file from.
    Files,
    /// System Settings, where people allow us something.
    Settings,
    Other,
}

pub struct Watch {
    monitors: Vec<Retained<AnyObject>>,
    notes: Vec<Retained<ProtocolObject<dyn NSObjectProtocol>>>,
}

impl Watch {
    pub fn new(mtm: MainThreadMarker, tell: impl Fn(Seen) + 'static) -> Self {
        let tell = Rc::new(tell);
        let (ours, front) = (tell.clone(), tell.clone());
        let moves = NSEventMask::MouseMoved | NSEventMask::LeftMouseDragged;
        // Events of other apps.
        let elsewhere = RcBlock::new(move |event: NonNull<NSEvent>| {
            let kind = unsafe { event.as_ref() }.r#type();
            let clicked = matches!(kind, NSEventType::LeftMouseDown | NSEventType::RightMouseDown);
            tell(if clicked { Seen::Outside } else { Seen::Pointer(pointer(mtm)) });
        });
        // Our own events, which the first one does not get.
        let here = RcBlock::new(move |event: NonNull<NSEvent>| {
            ours(Seen::Pointer(pointer(mtm)));
            event.as_ptr()
        });
        let clicks = NSEventMask::LeftMouseDown | NSEventMask::RightMouseDown;
        let monitors = [NSEvent::addGlobalMonitorForEventsMatchingMask_handler(moves | clicks, &elsewhere), unsafe {
            NSEvent::addLocalMonitorForEventsMatchingMask_handler(moves, &here)
        }];
        let switched = RcBlock::new(move |_: NonNull<NSNotification>| front(Seen::Front));
        let center = NSWorkspace::sharedWorkspace().notificationCenter();
        let names = unsafe { [NSWorkspaceDidActivateApplicationNotification, NSWorkspaceActiveSpaceDidChangeNotification] };
        let notes =
            names.map(|name| unsafe { center.addObserverForName_object_queue_usingBlock(Some(name), None, None, &switched) });
        Self { monitors: monitors.into_iter().flatten().collect(), notes: notes.into() }
    }
}

impl Drop for Watch {
    fn drop(&mut self) {
        for monitor in &self.monitors {
            unsafe { NSEvent::removeMonitor(monitor) };
        }
        let center = NSWorkspace::sharedWorkspace().notificationCenter();
        for note in &self.notes {
            unsafe { center.removeObserver((**note).as_ref()) };
        }
    }
}

fn whose(app: &NSRunningApplication) -> Whose {
    match app.bundleIdentifier().map(|id| id.to_string()).as_deref() {
        Some("com.apple.finder") => Whose::Files,
        Some("com.apple.systempreferences") => Whose::Settings,
        _ => Whose::Other,
    }
}

/// The app in front. `None` when that is us, or only a small question of macOS.
pub fn whose_front() -> Option<Whose> {
    let app = NSWorkspace::sharedWorkspace().frontmostApplication()?;
    let ordinary = app.activationPolicy() == NSApplicationActivationPolicy::Regular;
    (ordinary && app.processIdentifier() != std::process::id() as i32).then(|| whose(&app))
}

/// The window under the pointer.
pub fn whose_under(mtm: MainThreadMarker) -> Whose {
    let number = NSWindow::windowNumberAtPoint_belowWindowWithWindowNumber(NSEvent::mouseLocation(), 0, mtm);
    let list = windows(CGWindowListOption::OptionIncludingWindow, number as u32);
    let owner = list.first().and_then(|w| number_in(w, unsafe { kCGWindowOwnerPID }));
    let app = owner.and_then(|pid| NSRunningApplication::runningApplicationWithProcessIdentifier(pid as i32));
    app.map_or(Whose::Other, |app| whose(&app))
}

/// Another app fills this whole display. A space of its own has no desktop, which is how
/// it differs from a window that is only large.
pub fn is_covered(display: CGRect) -> Option<bool> {
    let list = windows(CGWindowListOption::OptionOnScreenOnly, 0);
    let there = |level: i64| {
        list.iter().filter(move |w| number_in(w, unsafe { kCGWindowLayer }) == Some(level)).filter_map(|w| bounds(w)).any(
            move |r| {
                let (bottom, end) = (r.origin.y + r.size.height, display.origin.y + display.size.height);
                // Beside a notch the window starts below the menu bar.
                let top = r.origin.y - display.origin.y;
                r.origin.x == display.origin.x
                    && r.size.width == display.size.width
                    && bottom >= end
                    && (0.0..=48.0).contains(&top)
            },
        )
    };
    Some(there(0) && !there(CGWindowLevelForKey(CGWindowLevelKey::DesktopIconWindowLevelKey) as i64))
}

type Info = CFDictionary<CFString, objc2_core_foundation::CFType>;

fn windows(which: CGWindowListOption, number: u32) -> Vec<CFRetained<Info>> {
    let Some(list) = CGWindowListCopyWindowInfo(which, number) else { return Vec::new() };
    // SAFETY: documented as an array of such dictionaries.
    let list: CFRetained<CFArray<Info>> = unsafe { CFRetained::cast_unchecked(list) };
    list.iter().collect()
}

fn number_in(window: &Info, key: &CFString) -> Option<i64> {
    window.get(key)?.downcast_ref::<CFNumber>()?.as_i64()
}

fn bounds(window: &Info) -> Option<CGRect> {
    let value = window.get(unsafe { kCGWindowBounds })?;
    let mut r = CGRect::default();
    unsafe { CGRectMakeWithDictionaryRepresentation(value.downcast_ref::<CFDictionary>(), &mut r) }.then_some(r)
}
