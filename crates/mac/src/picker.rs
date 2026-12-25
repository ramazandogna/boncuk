//! Choosing a window or an area to record, over the whole screen.

use std::cell::{Cell, RefCell};
use std::rc::{Rc, Weak};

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
use crate::view::{Input, Panel, TouchView, at_once, flip, pointer, rect};

const SMALLEST: f64 = 40.0;

type Answer = Box<dyn FnOnce(Option<Target>)>;

/// The cover of one display: its window, the shade, the edge of the choice, its frame.
type Cover = (Retained<Panel>, Retained<CAShapeLayer>, Retained<CALayer>, CGRect);

pub struct Picker {
    panels: RefCell<Vec<Cover>>,
    windows: Vec<(WindowId, CGRect)>,
    from: Cell<Option<CGPoint>>,
    chosen: Cell<Option<Target>>,
    answer: RefCell<Option<Answer>>,
    region: bool,
}

impl Picker {
    /// Calls `answer` once: with a window or an area, or with `None` after Esc.
    pub fn open(mtm: MainThreadMarker, region: bool, tongue: Tongue, answer: impl FnOnce(Option<Target>) + 'static) -> Rc<Self> {
        let picker = Rc::new_cyclic(|me: &Weak<Self>| {
            let mut panels = Vec::new();
            for screen in NSScreen::screens(mtm).iter() {
                let me = me.clone();
                let view = TouchView::new(mtm, move |input| {
                    if let Some(me) = me.upgrade() {
                        me.input(input);
                    }
                });
                view.set_cursor(if region { NSCursor::crosshairCursor() } else { NSCursor::pointingHandCursor() });
                let frame = flip(mtm, screen.frame());
                let panel = Panel::floating(mtm, &view, 3);
                panel.place(frame);
                panel.setAcceptsMouseMovedEvents(true);
                view.track_pointer();
                let shade = CAShapeLayer::new();
                shade.setFillColor(Some(&color(0x05080f, 0.45).CGColor()));
                shade.setFillRule(unsafe { kCAFillRuleEvenOdd });
                let edge = CALayer::new();
                edge.setBorderWidth(2.0);
                edge.setBorderColor(Some(&color(0x4aa9e4, 1.0).CGColor()));
                view.base().addSublayer(&shade);
                view.base().addSublayer(&edge);
                hint(mtm, &view, frame, if region { tongue.pick_region() } else { tongue.pick_window() }, tongue.pick_cancel());
                panel.orderFrontRegardless();
                panels.push((panel, shade, edge, frame));
            }
            Self {
                panels: RefCell::new(panels),
                windows: if region { Vec::new() } else { windows() },
                from: Cell::default(),
                chosen: Cell::default(),
                answer: RefCell::new(Some(Box::new(answer))),
                region,
            }
        });
        picker.draw();
        if let Some((panel, ..)) = picker.panels.borrow().first() {
            panel.makeKeyAndOrderFront(None);
        }
        if !region {
            picker.hover(pointer(mtm));
        }
        picker
    }

    fn input(&self, input: Input) {
        match input {
            Input::Key { code: 53, .. } => self.finish(None),
            Input::Move(at) if !self.region => self.hover(at),
            Input::Down(at) if self.region => self.from.set(Some(at)),
            Input::Drag(at) if self.region => {
                let Some(from) = self.from.get() else { return };
                // An area lives on one display: the one where the drag began.
                let panels = self.panels.borrow();
                let Some((.., screen)) = panels.iter().find(|p| holds(p.3, from)) else { return };
                let x = at.x.clamp(screen.origin.x, screen.origin.x + screen.size.width);
                let y = at.y.clamp(screen.origin.y, screen.origin.y + screen.size.height);
                let area = rect(from.x.min(x), from.y.min(y), (from.x - x).abs(), (from.y - y).abs());
                drop(panels);
                self.chosen.set(Some(Target::Region(area)));
                self.draw();
            }
            Input::Up(at) => {
                if !self.region {
                    self.hover(at);
                }
                match self.chosen.get() {
                    // A slip of the hand is not an area.
                    Some(Target::Region(r)) if r.size.width < SMALLEST || r.size.height < SMALLEST => {
                        self.chosen.set(None);
                        self.draw();
                    }
                    Some(target) => self.finish(Some(target)),
                    None => {}
                }
            }
            _ => {}
        }
    }

    fn hover(&self, at: CGPoint) {
        let found = self.windows.iter().find(|(_, frame)| holds(*frame, at));
        let target = found.map(|(id, frame)| Target::Window { id: *id, frame: *frame });
        if self.chosen.replace(target) != target {
            self.draw();
        }
    }

    fn draw(&self) {
        let area = match self.chosen.get() {
            Some(Target::Region(r) | Target::Window { frame: r, .. }) => Some(r),
            _ => None,
        };
        at_once(|| {
            for (_, shade, edge, screen) in self.panels.borrow().iter() {
                let path = CGMutablePath::new();
                let whole = rect(0.0, 0.0, screen.size.width, screen.size.height);
                unsafe { CGMutablePath::add_rect(Some(&path), std::ptr::null(), whole) };
                let here =
                    area.map(|a| rect(a.origin.x - screen.origin.x, a.origin.y - screen.origin.y, a.size.width, a.size.height));
                if let Some(here) = here {
                    unsafe { CGMutablePath::add_rect(Some(&path), std::ptr::null(), here) };
                    edge.setFrame(rect(here.origin.x - 2.0, here.origin.y - 2.0, here.size.width + 4.0, here.size.height + 4.0));
                }
                edge.setHidden(here.is_none());
                shade.setPath(Some(&path));
            }
        });
    }

    fn finish(&self, target: Option<Target>) {
        for (panel, ..) in self.panels.borrow().iter() {
            panel.orderOut(None);
        }
        let answer = self.answer.borrow_mut().take();
        if let Some(answer) = answer {
            answer(target);
        }
    }
}

fn holds(r: CGRect, p: CGPoint) -> bool {
    p.x >= r.origin.x && p.y >= r.origin.y && p.x <= r.origin.x + r.size.width && p.y <= r.origin.y + r.size.height
}

fn hint(mtm: MainThreadMarker, view: &TouchView, screen: CGRect, text: &str, below: &str) {
    for (text, size, y) in [(text, 24.0, 0.0), (below, 14.0, 36.0)] {
        let label = NSTextField::labelWithString(&NSString::from_str(text), mtm);
        label.setFont(Some(&NSFont::systemFontOfSize_weight(size, unsafe { NSFontWeightSemibold })));
        label.setTextColor(Some(&NSColor::whiteColor()));
        label.setAlignment(NSTextAlignment::Center);
        label.setFrame(rect(0.0, screen.size.height / 2.0 - 30.0 + y, screen.size.width, 34.0));
        view.addSubview(&label);
    }
}

/// Ordinary windows of other apps, from front to back.
fn windows() -> Vec<(WindowId, CGRect)> {
    each_window(CGWindowListOption::OptionOnScreenOnly | CGWindowListOption::ExcludeDesktopElements, 0)
        .filter(|w| w.layer == 0 && w.owner != std::process::id() as i64)
        .filter(|w| w.frame.size.width >= SMALLEST && w.frame.size.height >= SMALLEST)
        .map(|w| (w.id, w.frame))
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
                found.push(Listed { id: id as WindowId, layer, owner, frame });
            }
        }
    }
    found.into_iter()
}
