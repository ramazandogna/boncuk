//! Choosing a window or an area to record, over the whole screen.

use std::cell::{Cell, RefCell};
use std::rc::{Rc, Weak};

use boncuk_core::settings::Area;
use boncuk_core::words::Tongue;
use windows::Win32::Foundation::{HWND, LPARAM, RECT, TRUE};
use windows::Win32::Graphics::Dwm::{DWMWA_CLOAKED, DWMWA_EXTENDED_FRAME_BOUNDS, DwmGetWindowAttribute};
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::UI::Input::KeyboardAndMouse::VK_ESCAPE;
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::{BOOL, PCWSTR};

use crate::capture::{Target, WindowId};
use crate::paint::{Canvas, color, round};
use crate::text::line;
use crate::view::{Desk, Hand, Input, Main, Point, Rect, Sheet, holds, pointer, points, rect};

const SMALLEST: f64 = 40.0;
/// A hand that clicks moves a little. Further than this is a drag.
const SLIP: f64 = 6.0;

type Answer = Box<dyn FnOnce(Option<Target>)>;
/// What a cover shows: the chosen part with its name, and whether it is being drawn.
type Shown = (Option<(Rect, String)>, bool);

/// The cover of one display.
struct Cover {
    sheet: Sheet,
    desk: Desk,
    name: String,
    /// Drawing a whole display is work, so it is done only for a change.
    shown: RefCell<Option<Shown>>,
}

struct Window {
    id: WindowId,
    name: String,
    frame: Rect,
}

/// One click chooses a window, or the whole display when it lands on the desktop. With
/// `Area::Region` a drag chooses an area, and a click still works.
pub struct Picker {
    covers: Vec<Cover>,
    windows: Vec<Window>,
    words: (&'static str, &'static str),
    from: Cell<Option<Point>>,
    chosen: Cell<Option<Target>>,
    answer: RefCell<Option<Answer>>,
    area: Area,
}

impl Picker {
    /// Calls `answer` once: with what was chosen, or with `None` after Esc.
    pub fn open(main: Main, area: Area, tongue: Tongue, answer: impl FnOnce(Option<Target>) + 'static) -> Rc<Self> {
        let words = match area {
            Area::Display => (tongue.pick_display(), tongue.pick_cancel()),
            Area::Window => (tongue.pick_window(), tongue.pick_desktop()),
            Area::Region => (tongue.pick_region(), tongue.pick_click()),
        };
        // Before our own covers are there.
        let windows = if area == Area::Display { Vec::new() } else { windows() };
        let picker = Rc::new_cyclic(|me: &Weak<Self>| {
            let covers = Desk::all(main).into_iter().map(|desk| {
                let me = me.clone();
                let sheet = Sheet::new(main, move |input| {
                    if let Some(me) = me.upgrade() {
                        me.input(input);
                    }
                });
                sheet.set_hand(if area == Area::Region { Hand::Cross } else { Hand::Finger });
                Cover { sheet, desk, name: name_of(&desk), shown: RefCell::default() }
            });
            Self {
                covers: covers.collect(),
                windows,
                words,
                from: Cell::default(),
                chosen: Cell::default(),
                answer: RefCell::new(Some(Box::new(answer))),
                area,
            }
        });
        picker.hover(pointer(main));
        picker.draw();
        for cover in &picker.covers {
            cover.sheet.show();
        }
        if let Some(cover) = picker.covers.first() {
            cover.sheet.take_keys();
        }
        picker
    }

    fn input(&self, input: Input) {
        match input {
            Input::Key { code, .. } if code == VK_ESCAPE.0 => self.finish(None),
            // Between the press and the release only a drag may change the choice.
            Input::Move(at) if self.from.get().is_none() => self.hover(at),
            Input::Down(at) => self.from.set(Some(at)),
            Input::Drag(at) if self.area == Area::Region => {
                let Some(from) = self.from.get() else { return };
                let dragging = matches!(self.chosen.get(), Some(Target::Region(_)));
                if !dragging && (at.x - from.x).hypot(at.y - from.y) < SLIP {
                    return;
                }
                // An area lives on one display: the one where the drag began.
                let Some(screen) = self.covers.iter().map(|c| c.desk.frame).find(|f| holds(*f, from)) else { return };
                let x = at.x.clamp(screen.origin.x, screen.origin.x + screen.size.width);
                let y = at.y.clamp(screen.origin.y, screen.origin.y + screen.size.height);
                let area = rect(from.x.min(x), from.y.min(y), (from.x - x).abs(), (from.y - y).abs());
                self.chosen.set(Some(Target::Region(area)));
                self.draw();
            }
            Input::Up(at) => {
                self.from.set(None);
                match self.chosen.get() {
                    // Too small to be meant.
                    Some(Target::Region(r)) if r.size.width < SMALLEST || r.size.height < SMALLEST => self.hover(at),
                    Some(target @ Target::Region(_)) => self.finish(Some(target)),
                    _ => {
                        self.hover(at);
                        if let Some(target) = self.chosen.get() {
                            self.finish(Some(target));
                        }
                    }
                }
            }
            _ => {}
        }
    }

    fn hover(&self, at: Point) {
        let window = self.windows.iter().find(|w| holds(w.frame, at));
        let display = || self.covers.iter().find(|c| holds(c.desk.frame, at)).map(|c| Target::Display(c.desk.id));
        let target = window.map(|w| Target::Window { id: w.id, frame: w.frame }).or_else(display);
        if self.chosen.replace(target) != target {
            self.draw();
        }
    }

    /// Where the choice is and what it is called. An area shows its size.
    fn describe(&self) -> Option<(Rect, String)> {
        Some(match self.chosen.get()? {
            Target::Region(r) => (r, format!("{:.0} × {:.0}", r.size.width, r.size.height)),
            Target::Window { id, frame } => (frame, self.windows.iter().find(|w| w.id == id)?.name.clone()),
            Target::Display(id) => {
                let cover = self.covers.iter().find(|c| c.desk.id == id)?;
                (cover.desk.frame, cover.name.clone())
            }
        })
    }

    fn draw(&self) {
        let choice = self.describe();
        let dragging = matches!(self.chosen.get(), Some(Target::Region(_)));
        for cover in &self.covers {
            let here = choice.as_ref().and_then(|(r, name)| Some((part(*r, cover.desk.frame)?, name.clone())));
            let shown = Some((here, dragging));
            if *cover.shown.borrow() != shown {
                self.paint(cover, shown.as_ref().expect("just made"));
                *cover.shown.borrow_mut() = shown;
            }
        }
    }

    fn paint(&self, cover: &Cover, (here, dragging): &Shown) {
        let (screen, scale) = (cover.desk.frame.size, cover.desk.scale);
        let mut canvas = Canvas::new(0.0, 0.0, screen.width, screen.height, scale);
        canvas.pixels.fill(color(0x05080f, 0.45));
        let write = |canvas: &mut Canvas, words: &str, size: f64, y: f64| {
            let words = line(words, size * scale, ((screen.width - 40.0) * scale) as u32);
            canvas.stamp(&words, (screen.width - words.width() as f64 / scale) / 2.0, y);
        };
        if let Some((r, name)) = here {
            let (x, y, width, height) = (r.origin.x, r.origin.y, r.size.width, r.size.height);
            // Only an area that was drawn is cut out. Under the crosshair a window gets just
            // an edge, or the whole display would look chosen before anything is drawn.
            if *dragging || self.area != Area::Region {
                // Nearly clear: Windows gives clicks on clear places to the app below.
                cut(&mut canvas, *r);
            }
            canvas.stroke(&round(x + 1.5, y + 1.5, width - 3.0, height - 3.0, 4.0), color(0x4aa9e4, 1.0), 3.0);
            let words = line(name, 15.0 * scale, (392.0 * scale) as u32);
            let (w, h) = (words.width() as f64 / scale, words.height() as f64 / scale);
            let wide = w + 28.0;
            // Below the hints, which are in the middle of the display.
            let left = (x + (width - wide) / 2.0).clamp(8.0, (screen.width - wide - 8.0).max(8.0));
            let top = (y + height - 50.0).max(y + 6.0);
            canvas.fill(&round(left, top, wide, 30.0, 12.0), color(0x1238b0, 0.95));
            canvas.stamp(&words, left + 14.0, top + (30.0 - h) / 2.0);
        }
        if !dragging {
            write(&mut canvas, self.words.0, 24.0, screen.height / 2.0 - 34.0);
            write(&mut canvas, self.words.1, 14.0, screen.height / 2.0 + 8.0);
        }
        cover.sheet.draw(&cover.desk, &canvas);
    }

    fn finish(&self, target: Option<Target>) {
        self.uncover();
        let answer = self.answer.borrow_mut().take();
        if let Some(answer) = answer {
            answer(target);
        }
    }

    fn uncover(&self) {
        for cover in &self.covers {
            cover.sheet.hide();
        }
    }
}

/// A cover takes every click, so none may outlive the choice, however that ended.
impl Drop for Picker {
    fn drop(&mut self) {
        self.uncover();
    }
}

fn cut(canvas: &mut Canvas, r: Rect) {
    let (width, height) = (canvas.pixels.width() as usize, canvas.pixels.height() as usize);
    let at = |v: f64, most: usize| ((v * canvas.scale).round().max(0.0) as usize).min(most);
    let (left, right) = (at(r.origin.x, width), at(r.origin.x + r.size.width, width));
    let (top, bottom) = (at(r.origin.y, height), at(r.origin.y + r.size.height, height));
    for line in canvas.pixels.data_mut().chunks_exact_mut(width * 4).take(bottom).skip(top) {
        line[left * 4..right * 4].chunks_exact_mut(4).for_each(|p| p.copy_from_slice(&[0, 0, 0, 1]));
    }
}

/// The part of a rectangle that is on this display, counted from its corner.
fn part(r: Rect, screen: Rect) -> Option<Rect> {
    let (left, top) = (r.origin.x.max(screen.origin.x), r.origin.y.max(screen.origin.y));
    let right = (r.origin.x + r.size.width).min(screen.origin.x + screen.size.width);
    let bottom = (r.origin.y + r.size.height).min(screen.origin.y + screen.size.height);
    (right > left && bottom > top).then(|| rect(left - screen.origin.x, top - screen.origin.y, right - left, bottom - top))
}

/// The name of the screen that is connected there.
fn name_of(desk: &Desk) -> String {
    let words = |name: &[u16]| String::from_utf16_lossy(&name[..name.iter().position(|c| *c == 0).unwrap_or(name.len())]);
    let mut about = MONITORINFOEXW::default();
    about.monitorInfo.cbSize = size_of::<MONITORINFOEXW>() as u32;
    let mut device = DISPLAY_DEVICEW { cb: size_of::<DISPLAY_DEVICEW>() as u32, ..Default::default() };
    unsafe {
        let _ = GetMonitorInfoW(HMONITOR(desk.id as i32 as isize as *mut _), (&raw mut about).cast());
        let _ = EnumDisplayDevicesW(PCWSTR(about.szDevice.as_ptr()), 0, &mut device, 0);
    }
    words(&device.DeviceString)
}

/// Ordinary windows of other apps, from front to back.
fn windows() -> Vec<Window> {
    unsafe extern "system" fn each(window: HWND, found: LPARAM) -> BOOL {
        // SAFETY: the list below lives until the call returns.
        let found = unsafe { &mut *(found.0 as *mut Vec<Window>) };
        found.extend(ordinary(window));
        TRUE
    }
    let mut found: Vec<Window> = Vec::new();
    let _ = unsafe { EnumWindows(Some(each), LPARAM(&raw mut found as isize)) };
    found
}

fn ordinary(window: HWND) -> Option<Window> {
    unsafe {
        let mut owner = 0;
        GetWindowThreadProcessId(window, Some(&mut owner));
        let style = GetWindowLongPtrW(window, GWL_EXSTYLE) as u32;
        if owner == std::process::id() || !IsWindowVisible(window).as_bool() || style & WS_EX_TOOLWINDOW.0 != 0 || IsIconic(window).as_bool() {
            return None;
        }
        // Apps from the store stay in the list while they sleep, but Windows hides them.
        let mut hidden = 0u32;
        let _ = DwmGetWindowAttribute(window, DWMWA_CLOAKED, (&raw mut hidden).cast(), 4);
        let mut class = [0u16; 32];
        let length = GetClassNameW(window, &mut class) as usize;
        let desktop = ["Progman", "WorkerW", "Shell_TrayWnd", "Shell_SecondaryTrayWnd"];
        if hidden != 0 || desktop.contains(&String::from_utf16_lossy(&class[..length]).as_str()) {
            return None;
        }
        let mut name = [0u16; 256];
        let length = GetWindowTextW(window, &mut name) as usize;
        let name = String::from_utf16_lossy(&name[..length]);
        let id = window.0 as usize as u32;
        let frame = window_frame(id).filter(|r| r.size.width >= SMALLEST && r.size.height >= SMALLEST)?;
        (!name.is_empty()).then_some(Window { id, name, frame })
    }
}

/// Where a window is now, or `None` when it is closed.
pub fn window_frame(id: WindowId) -> Option<Rect> {
    let window = HWND(id as i32 as isize as *mut _);
    let mut r = RECT::default();
    unsafe {
        if !IsWindow(Some(window)).as_bool() {
            return None;
        }
        if IsIconic(window).as_bool() {
            // Put away, but not closed. It is still known where it comes back.
            let mut about = WINDOWPLACEMENT { length: size_of::<WINDOWPLACEMENT>() as u32, ..Default::default() };
            GetWindowPlacement(window, &mut about).ok()?;
            return points(about.rcNormalPosition);
        }
        // Without the clear edge around it that is there to be dragged.
        let size = size_of::<RECT>() as u32;
        if DwmGetWindowAttribute(window, DWMWA_EXTENDED_FRAME_BOUNDS, (&raw mut r).cast(), size).is_err() {
            GetWindowRect(window, &mut r).ok()?;
        }
    }
    points(r)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_choice_is_cut_at_the_edge_of_the_display() {
        let left = rect(0.0, 0.0, 1000.0, 800.0);
        let right = rect(1000.0, -200.0, 1920.0, 1080.0);
        let window = rect(900.0, 100.0, 300.0, 200.0);
        assert_eq!(part(window, left), Some(rect(900.0, 100.0, 100.0, 200.0)));
        assert_eq!(part(window, right), Some(rect(0.0, 300.0, 200.0, 200.0)));
        assert_eq!(part(rect(0.0, 0.0, 50.0, 50.0), right), None);
    }
}
