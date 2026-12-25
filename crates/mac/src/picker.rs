//! Choosing a window or an area to record, over the whole screen.

use std::cell::{Cell, RefCell};
use std::rc::{Rc, Weak};

use boncuk_core::settings::Area;
use boncuk_core::words::Tongue;
use objc2::MainThreadMarker;
use objc2::rc::Retained;
use objc2_app_kit::*;
use objc2_core_foundation::{CFArray, CFDictionary, CFNumber, CFRetained, CFString, CGPoint, CGRect};
use objc2_core_graphics::*;
use objc2_foundation::NSString;
use objc2_quartz_core::{CALayer, CAShapeLayer, kCAFillRuleEvenOdd};

use crate::capture::{Target, WindowId};
use crate::overlay::color;
use crate::view::{Input, Panel, TouchView, at_once, display_id, flip, holds, pointer, rect};

const SMALLEST: f64 = 40.0;
/// A hand that clicks moves a little. Further than this is a drag.
const SLIP: f64 = 6.0;

type Answer = Box<dyn FnOnce(Option<Target>)>;

/// The cover of one display.
struct Cover {
    panel: Retained<Panel>,
    shade: Retained<CAShapeLayer>,
    edge: Retained<CALayer>,
    /// What would be recorded, in words.
    name: Retained<NSTextField>,
    hints: [Retained<NSTextField>; 2],
    display: Display,
}

struct Display {
    id: u32,
    name: String,
    frame: CGRect,
}

struct Window {
    id: WindowId,
    name: String,
    frame: CGRect,
}

/// One click chooses a window, or the whole display when it lands on the desktop or
/// the menu bar. With `Area::Region` a drag chooses an area, and a click still works.
pub struct Picker {
    covers: Vec<Cover>,
    windows: Vec<Window>,
    from: Cell<Option<CGPoint>>,
    chosen: Cell<Option<Target>>,
    answer: RefCell<Option<Answer>>,
    area: Area,
}

impl Picker {
    /// Calls `answer` once: with what was chosen, or with `None` after Esc.
    pub fn open(mtm: MainThreadMarker, area: Area, tongue: Tongue, answer: impl FnOnce(Option<Target>) + 'static) -> Rc<Self> {
        let (title, below) = match area {
            Area::Display => (tongue.pick_display(), tongue.pick_cancel()),
            Area::Window => (tongue.pick_window(), tongue.pick_desktop()),
            Area::Region => (tongue.pick_region(), tongue.pick_click()),
        };
        // Before our own covers are there.
        let windows = if area == Area::Display { Vec::new() } else { windows() };
        let picker = Rc::new_cyclic(|me: &Weak<Self>| {
            let mut covers = Vec::new();
            for screen in NSScreen::screens(mtm).iter() {
                let me = me.clone();
                let view = TouchView::new(mtm, move |input| {
                    if let Some(me) = me.upgrade() {
                        me.input(input);
                    }
                });
                view.set_cursor(if area == Area::Region { NSCursor::crosshairCursor() } else { NSCursor::pointingHandCursor() });
                let frame = flip(mtm, screen.frame());
                let panel = Panel::floating(mtm, &view, 3);
                panel.place(frame);
                // What is chosen is a clear hole in the shade, and macOS gives clicks on clear
                // places to the app below unless a window says that it wants them.
                panel.setIgnoresMouseEvents(false);
                panel.setAcceptsMouseMovedEvents(true);
                view.track_pointer();
                let shade = CAShapeLayer::new();
                shade.setFillColor(Some(&color(0x05080f, 0.45).CGColor()));
                shade.setFillRule(unsafe { kCAFillRuleEvenOdd });
                let edge = CALayer::new();
                edge.setBorderWidth(3.0);
                edge.setCornerRadius(4.0);
                edge.setBorderColor(Some(&color(0x4aa9e4, 1.0).CGColor()));
                view.base().addSublayer(&shade);
                view.base().addSublayer(&edge);
                let hints = [(title, 24.0, -30.0), (below, 14.0, 8.0)].map(|(text, size, y)| {
                    let label = words(mtm, &view, size);
                    label.setStringValue(&NSString::from_str(text));
                    label.setFrame(rect(0.0, frame.size.height / 2.0 + y, frame.size.width, 34.0));
                    label
                });
                let name = words(mtm, &view, 15.0);
                name.setWantsLayer(true);
                if let Some(layer) = name.layer() {
                    layer.setBackgroundColor(Some(&color(0x1238b0, 0.95).CGColor()));
                    layer.setCornerRadius(12.0);
                }
                name.setHidden(true);
                panel.orderFrontRegardless();
                let display = Display { id: display_id(&screen), name: screen.localizedName().to_string(), frame };
                covers.push(Cover { panel, shade, edge, name, hints, display });
            }
            Self {
                covers,
                windows,
                from: Cell::default(),
                chosen: Cell::default(),
                answer: RefCell::new(Some(Box::new(answer))),
                area,
            }
        });
        if let Some(cover) = picker.covers.first() {
            cover.panel.makeKeyAndOrderFront(None);
        }
        picker.draw();
        picker.hover(pointer(mtm));
        picker
    }

    fn input(&self, input: Input) {
        match input {
            Input::Key { code: 53, .. } => self.finish(None),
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
                let Some(screen) = self.covers.iter().map(|c| c.display.frame).find(|f| holds(*f, from)) else { return };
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

    fn hover(&self, at: CGPoint) {
        let window = self.windows.iter().find(|w| holds(w.frame, at));
        let display = || self.covers.iter().find(|c| holds(c.display.frame, at)).map(|c| Target::Display(c.display.id));
        let target = window.map(|w| Target::Window { id: w.id, frame: w.frame }).or_else(display);
        if self.chosen.replace(target) != target {
            self.draw();
        }
    }

    /// Where the choice is and what it is called. An area shows its size.
    fn describe(&self) -> Option<(CGRect, String)> {
        Some(match self.chosen.get()? {
            Target::Region(r) => (r, format!("{:.0} × {:.0}", r.size.width, r.size.height)),
            Target::Window { id, frame } => (frame, self.windows.iter().find(|w| w.id == id)?.name.clone()),
            Target::Display(id) => {
                let display = &self.covers.iter().find(|c| c.display.id == id)?.display;
                (display.frame, display.name.clone())
            }
        })
    }

    fn draw(&self) {
        let choice = self.describe();
        let dragging = matches!(self.chosen.get(), Some(Target::Region(_)));
        // Only an area that was drawn is cut out. Under the crosshair a window gets just an
        // edge, or the whole display would look chosen before anything is drawn.
        let cut = dragging || self.area != Area::Region;
        at_once(|| {
            for cover in &self.covers {
                let screen = cover.display.frame;
                let path = CGMutablePath::new();
                let whole = rect(0.0, 0.0, screen.size.width, screen.size.height);
                unsafe { CGMutablePath::add_rect(Some(&path), std::ptr::null(), whole) };
                let here = choice.as_ref().and_then(|(r, name)| Some((part(*r, screen)?, name)));
                if let Some((here, name)) = &here {
                    if cut {
                        unsafe { CGMutablePath::add_rect(Some(&path), std::ptr::null(), *here) };
                    }
                    cover.edge.setFrame(*here);
                    cover.name.setStringValue(&NSString::from_str(name));
                    let width = (cover.name.intrinsicContentSize().width + 28.0).min(420.0);
                    // Below the hints, which are in the middle of the display.
                    let x =
                        (here.origin.x + (here.size.width - width) / 2.0).clamp(8.0, (screen.size.width - width - 8.0).max(8.0));
                    let y = (here.origin.y + here.size.height - 46.0).max(here.origin.y + 6.0);
                    cover.name.setFrame(rect(x, y, width, 24.0));
                }
                cover.edge.setHidden(here.is_none());
                cover.name.setHidden(here.is_none());
                cover.shade.setPath(Some(&path));
                for hint in &cover.hints {
                    hint.setHidden(dragging);
                }
            }
        });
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
            cover.panel.orderOut(None);
        }
    }
}

/// A cover takes every click, so none may outlive the choice, however that ended.
impl Drop for Picker {
    fn drop(&mut self) {
        self.uncover();
    }
}

/// The part of a rectangle that is on this display, counted from its corner.
fn part(r: CGRect, screen: CGRect) -> Option<CGRect> {
    let (left, top) = (r.origin.x.max(screen.origin.x), r.origin.y.max(screen.origin.y));
    let right = (r.origin.x + r.size.width).min(screen.origin.x + screen.size.width);
    let bottom = (r.origin.y + r.size.height).min(screen.origin.y + screen.size.height);
    (right > left && bottom > top).then(|| rect(left - screen.origin.x, top - screen.origin.y, right - left, bottom - top))
}

fn words(mtm: MainThreadMarker, view: &TouchView, size: f64) -> Retained<NSTextField> {
    let label = NSTextField::labelWithString(&NSString::from_str(""), mtm);
    label.setFont(Some(&NSFont::systemFontOfSize_weight(size, unsafe { NSFontWeightSemibold })));
    label.setTextColor(Some(&NSColor::whiteColor()));
    label.setAlignment(NSTextAlignment::Center);
    label.setLineBreakMode(NSLineBreakMode::ByTruncatingTail);
    view.addSubview(&label);
    label
}

/// Ordinary windows of other apps, from front to back.
fn windows() -> Vec<Window> {
    each_window(CGWindowListOption::OptionOnScreenOnly | CGWindowListOption::ExcludeDesktopElements, 0)
        .filter(|w| w.layer == 0 && w.owner != std::process::id() as i64)
        .filter(|w| w.frame.size.width >= SMALLEST && w.frame.size.height >= SMALLEST)
        .map(|w| Window { id: w.id, name: w.name, frame: w.frame })
        .collect()
}

/// Where a window is now, or `None` when it is closed.
pub fn window_frame(id: WindowId) -> Option<CGRect> {
    each_window(CGWindowListOption::OptionIncludingWindow, id).find(|w| w.id == id).map(|w| w.frame)
}

struct Listed {
    id: WindowId,
    layer: i64,
    owner: i64,
    /// The app it belongs to.
    name: String,
    frame: CGRect,
}

fn each_window(option: CGWindowListOption, relative: WindowId) -> impl Iterator<Item = Listed> {
    let list: Option<CFRetained<CFArray>> = CGWindowListCopyWindowInfo(option, relative);
    let mut found = Vec::new();
    if let Some(list) = list {
        for i in 0..list.count() {
            // SAFETY: the list holds dictionaries with the documented keys.
            unsafe {
                let Some(about) = list.value_at_index(i).cast::<CFDictionary>().as_ref() else { continue };
                let number =
                    |key: &CFString| about.value((&raw const *key).cast()).cast::<CFNumber>().as_ref().and_then(|n| n.as_i64());
                let mut frame = CGRect::default();
                let Some(bounds) = about.value((&raw const *kCGWindowBounds).cast()).cast::<CFDictionary>().as_ref() else {
                    continue;
                };
                if !CGRectMakeWithDictionaryRepresentation(Some(bounds), &mut frame) {
                    continue;
                }
                let (Some(id), Some(layer), Some(owner)) =
                    (number(kCGWindowNumber), number(kCGWindowLayer), number(kCGWindowOwnerPID))
                else {
                    continue;
                };
                let name = about.value((&raw const *kCGWindowOwnerName).cast()).cast::<CFString>().as_ref();
                let name = name.map(|n| n.to_string()).unwrap_or_default();
                found.push(Listed { id: id as WindowId, layer, owner, name, frame });
            }
        }
    }
    found.into_iter()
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
