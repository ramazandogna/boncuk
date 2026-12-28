//! The window around the web view. The page draws its own background, because Windows
//! puts its glass only behind a whole window and not behind the parts of one.

use std::cell::Cell;

use serde::Deserialize;
use windows::Win32::Foundation::HWND;
use windows::Win32::UI::WindowsAndMessaging::*;

use crate::view::{Main, Rect, pixels, rect};

/// A part of the page that has a background, in page points.
#[derive(Clone, Copy, Debug, PartialEq, Deserialize)]
pub struct Pane {
    pub x: f64,
    pub y: f64,
    pub width: f64,
    pub height: f64,
    pub radius: f64,
}

/// The window that a page is in, for things that start there.
pub struct Page;

pub struct Host {
    window: HWND,
    corner: Cell<(f64, f64)>,
    size: Cell<(f64, f64)>,
    open: Cell<bool>,
    /// Who had the keys before us, and gets them back.
    before: Cell<HWND>,
}

impl Host {
    /// # Safety
    /// `window` is a window that is alive.
    pub unsafe fn new(_: Main, window: *mut std::ffi::c_void, width: f64) -> Self {
        Self {
            window: HWND(window),
            corner: Cell::default(),
            size: Cell::new((width, 400.0)),
            open: Cell::new(false),
            before: Cell::default(),
        }
    }

    pub fn move_to(&self, x: f64, y: f64) {
        self.corner.set((x, y));
        self.fit();
    }

    /// The page tells its size.
    pub fn layout(&self, width: f64, height: f64, _panes: Vec<Pane>) {
        if self.size.replace((width, height)) != (width, height) {
            self.fit();
        }
    }

    fn fit(&self) {
        let Some((_, r)) = pixels(self.frame()) else { return };
        let how = SWP_NOZORDER | SWP_NOACTIVATE;
        let _ = unsafe { SetWindowPos(self.window, None, r.left, r.top, r.right - r.left, r.bottom - r.top, how) };
    }

    pub fn is_open(&self) -> bool {
        self.open.get()
    }

    /// Comes to the front with the keys, and remembers who had them.
    pub fn open(&self) {
        let front = unsafe { GetForegroundWindow() };
        if !self.open.replace(true) && front != self.window {
            self.before.set(front);
        }
        self.show();
        self.take_keys();
    }

    /// Shows the page without taking the keys, and gives them back when it had them.
    pub fn open_quietly(&self) {
        self.open.set(true);
        self.show();
        let before = self.before.take();
        if unsafe { GetForegroundWindow() } == self.window && !before.is_invalid() {
            let _ = unsafe { SetForegroundWindow(before) };
        }
    }

    pub fn close(&self) {
        if !self.open.replace(false) {
            return;
        }
        let had_keys = unsafe { GetForegroundWindow() } == self.window;
        let _ = unsafe { ShowWindow(self.window, SW_HIDE) };
        let before = self.before.take();
        // Only when nobody else has taken them: a click elsewhere is an answer too.
        if had_keys && !before.is_invalid() && unsafe { IsWindow(Some(before)) }.as_bool() {
            let _ = unsafe { SetForegroundWindow(before) };
        }
    }

    /// Windows closes without a fade anyway.
    pub fn close_now(&self) {
        self.close();
    }

    fn show(&self) {
        let how = SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE | SWP_SHOWWINDOW;
        let _ = unsafe { SetWindowPos(self.window, Some(HWND_TOPMOST), 0, 0, 0, 0, how) };
    }

    /// Hides at once, for the window picker.
    pub fn set_hidden(&self, hidden: bool) {
        if hidden {
            let _ = unsafe { ShowWindow(self.window, SW_HIDE) };
        } else if self.open.get() {
            self.show();
            self.take_keys();
        }
    }

    /// Lets the windows of Windows and of other apps come in front, or not.
    pub fn yield_front(&self, yields: bool) {
        let how = SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE;
        let place = if yields { HWND_NOTOPMOST } else { HWND_TOPMOST };
        let _ = unsafe { SetWindowPos(self.window, Some(place), 0, 0, 0, 0, how) };
    }

    /// Something is dragged out of the window. What is under it must be free to take it.
    pub fn step_back(&self, back: bool) {
        if back {
            let _ = unsafe { ShowWindow(self.window, SW_HIDE) };
        } else {
            self.show();
        }
    }

    pub fn page(&self) -> &Page {
        &Page
    }

    pub fn take_keys(&self) {
        let _ = unsafe { SetForegroundWindow(self.window) };
    }

    /// Where the page is, for the bead to bounce off.
    pub fn frame(&self) -> Rect {
        let ((x, y), (width, height)) = (self.corner.get(), self.size.get());
        rect(x, y, width, height)
    }
}
