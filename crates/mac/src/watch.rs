//! Tells where the pointer goes, on the whole screen. macOS calls us when something
//! happens, so this costs nothing while the mouse is still. It needs no permission,
//! because it never sees a key.

use std::ptr::NonNull;
use std::rc::Rc;

use block2::RcBlock;
use objc2::MainThreadMarker;
use objc2::rc::Retained;
use objc2::runtime::AnyObject;
use objc2_app_kit::{NSEvent, NSEventMask, NSEventType};
use objc2_core_foundation::CGPoint;

use crate::view::pointer;

pub enum Seen {
    Pointer(CGPoint),
    /// Something that is not ours was clicked.
    Outside,
}

pub struct Watch(Vec<Retained<AnyObject>>);

impl Watch {
    pub fn new(mtm: MainThreadMarker, tell: impl Fn(Seen) + 'static) -> Self {
        let tell = Rc::new(tell);
        let ours = tell.clone();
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
        Self(monitors.into_iter().flatten().collect())
    }
}

impl Drop for Watch {
    fn drop(&mut self) {
        for monitor in &self.0 {
            unsafe { NSEvent::removeMonitor(monitor) };
        }
    }
}
