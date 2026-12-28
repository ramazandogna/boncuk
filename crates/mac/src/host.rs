//! The panel around the web view: glass, no title bar, and it leaves the app in
//! front where it is.

use std::cell::{Cell, RefCell};

use objc2::rc::Retained;
use objc2::runtime::AnyClass;
use objc2::{MainThreadMarker, MainThreadOnly, msg_send};
use objc2_app_kit::*;
use objc2_core_foundation::CGRect;
use serde::Deserialize;

use crate::view::{Panel, TouchView, rect, reduce_motion};

/// A pane of glass behind a part of the page, in page points.
#[derive(Clone, Copy, Debug, PartialEq, Deserialize)]
pub struct Pane {
    pub x: f64,
    pub y: f64,
    pub width: f64,
    pub height: f64,
    pub radius: f64,
}

pub struct Host {
    mtm: MainThreadMarker,
    panel: Retained<Panel>,
    root: Retained<TouchView>,
    web: Retained<NSView>,
    glass: RefCell<Vec<Retained<NSView>>>,
    panes: RefCell<Vec<Pane>>,
    /// Top left of the page on the main display.
    corner: Cell<(f64, f64)>,
    size: Cell<(f64, f64)>,
    open: Cell<bool>,
}

impl Host {
    /// Takes the web view out of its own window, which stays hidden.
    ///
    /// # Safety
    /// `web` is a view that is alive.
    pub unsafe fn new(mtm: MainThreadMarker, web: *mut std::ffi::c_void, width: f64) -> Self {
        // SAFETY: promised by the caller.
        let web = unsafe { Retained::retain(web.cast::<NSView>()) }.expect("the web view exists");
        let root = TouchView::new(mtm, |_| {});
        let panel = Panel::floating(mtm, &root, 1);
        web.removeFromSuperview();
        root.addSubview(&web);
        Self {
            mtm,
            panel,
            root,
            web,
            glass: RefCell::default(),
            panes: RefCell::default(),
            corner: Cell::default(),
            size: Cell::new((width, 400.0)),
            open: Cell::new(false),
        }
    }

    pub fn move_to(&self, x: f64, y: f64) {
        self.corner.set((x, y));
        self.fit();
    }

    /// The page tells its size and where it wants glass.
    pub fn layout(&self, width: f64, height: f64, panes: Vec<Pane>) {
        if self.size.replace((width, height)) != (width, height) {
            self.fit();
        }
        if *self.panes.borrow() != panes {
            for old in self.glass.borrow_mut().drain(..) {
                old.removeFromSuperview();
            }
            let views = panes.iter().map(|p| self.pane(*p)).collect();
            *self.glass.borrow_mut() = views;
            *self.panes.borrow_mut() = panes;
        }
    }

    fn fit(&self) {
        let ((x, y), (width, height)) = (self.corner.get(), self.size.get());
        self.panel.place(rect(x, y, width, height));
        self.web.setFrame(rect(0.0, 0.0, width, height));
    }

    fn pane(&self, pane: Pane) -> Retained<NSView> {
        let frame = rect(pane.x, pane.y, pane.width, pane.height);
        let radius = pane.radius.min(pane.height / 2.0);
        // Real glass from macOS 26 on. The page draws its colour over it.
        let view: Retained<NSView> = if AnyClass::get(c"NSGlassEffectView").is_some() {
            let glass = NSGlassEffectView::initWithFrame(NSGlassEffectView::alloc(self.mtm), frame);
            glass.setCornerRadius(radius);
            glass.into_super()
        } else {
            let glass = NSVisualEffectView::initWithFrame(NSVisualEffectView::alloc(self.mtm), frame);
            glass.setMaterial(NSVisualEffectMaterial::Popover);
            glass.setState(NSVisualEffectState::Active);
            glass.setWantsLayer(true);
            if let Some(layer) = glass.layer() {
                layer.setCornerRadius(radius);
                layer.setMasksToBounds(true);
            }
            glass.into_super()
        };
        self.root.addSubview_positioned_relativeTo(&view, NSWindowOrderingMode::Below, Some(&self.web));
        view
    }

    pub fn is_open(&self) -> bool {
        self.open.get()
    }

    /// Fades in and takes the keys, but not the front app's place.
    pub fn open(&self) {
        self.panel.setIgnoresMouseEvents(false);
        if !self.open.replace(true) && !self.panel.isVisible() {
            self.panel.setAlphaValue(0.0);
        }
        self.panel.makeKeyAndOrderFront(None);
        self.panel.makeFirstResponder(Some(&self.web));
        self.fade(1.0);
    }

    /// Shows the page without taking the keys, and gives them back when it had them.
    pub fn open_quietly(&self) {
        self.panel.setIgnoresMouseEvents(false);
        if !self.open.replace(true) && !self.panel.isVisible() {
            self.panel.setAlphaValue(0.0);
        }
        if self.panel.isKeyWindow() {
            self.panel.orderOut(None);
        }
        self.panel.orderFrontRegardless();
        self.fade(1.0);
    }

    pub fn close(&self) {
        self.open.set(false);
        self.fade(0.0);
        let panel = self.panel.clone();
        crate::view::after(std::time::Duration::from_millis(150), move || {
            // It may have been opened again in the meantime.
            if panel.alphaValue() < 0.5 {
                panel.orderOut(None);
            }
        });
    }

    /// Hides at once, for the window picker.
    pub fn set_hidden(&self, hidden: bool) {
        if hidden { self.panel.orderOut(None) } else { self.panel.makeKeyAndOrderFront(None) }
    }

    /// Lets windows of other apps and questions of macOS come in front, or not.
    pub fn yield_front(&self, yields: bool) {
        self.panel.setLevel(if yields { NSNormalWindowLevel } else { NSStatusWindowLevel + 1 });
    }

    /// Something is dragged out of the window. What is under the window must be free to
    /// take it.
    pub fn step_back(&self, back: bool) {
        self.panel.setIgnoresMouseEvents(back);
        self.fade(if back { 0.0 } else { 1.0 });
    }

    pub fn page(&self) -> &NSView {
        &self.web
    }

    pub fn take_keys(&self) {
        self.panel.makeKeyWindow();
        self.panel.makeFirstResponder(Some(&self.web));
    }

    /// Where the page is, for the bead to bounce off.
    pub fn frame(&self) -> CGRect {
        let ((x, y), (width, height)) = (self.corner.get(), self.size.get());
        rect(x, y, width, height)
    }

    fn fade(&self, to: f64) {
        if reduce_motion() {
            return self.panel.setAlphaValue(to);
        }
        NSAnimationContext::beginGrouping();
        NSAnimationContext::currentContext().setDuration(0.14);
        let moving: Retained<Panel> = unsafe { msg_send![&*self.panel, animator] };
        moving.setAlphaValue(to);
        NSAnimationContext::endGrouping();
    }
}
