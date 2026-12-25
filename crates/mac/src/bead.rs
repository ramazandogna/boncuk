//! The bead on its cord. It moves when it is touched, and once in a while when a
//! breeze goes by. In between nothing runs: the eye follows the pointer only when
//! macOS says that the pointer has moved.

use std::cell::{Cell, RefCell};
use std::path::PathBuf;
use std::rc::{Rc, Weak};
use std::time::Duration;

use boncuk_core::settings::BeadSize;
use objc2::MainThreadMarker;
use objc2::rc::Retained;
use objc2_app_kit::{NSAccessibilityButtonRole, NSColor, NSCursor, NSWindowOcclusionState};
use objc2_core_foundation::{CFRetained, CGPoint, CGRect, CGSize};
use objc2_core_graphics::{CGMutablePath, CGPath};
use objc2_quartz_core::{CALayer, CAShapeLayer, CATransform3D, kCALineCapRound};

use crate::view::{Desk, Input, Panel, TouchView, after, at_once, gently, rect, reduce_motion, set_image, svg};

const CALM: &str = include_str!("../../../design/icon/boncuk.svg");
const LIVE: &str = include_str!("../../../design/icon/boncuk-recording.svg");
/// The box of the drawing: left, top, width, height. The cord holds it at (50, 0).
const BOX: (f64, f64, f64, f64) = (4.0, -8.0, 92.0, 106.0);
/// The middle of the eye in the drawing.
const EYE: (f64, f64) = (54.0, 57.0);
/// How far the iris can move before it leaves the white, in units of the drawing.
const GAZE: f64 = 6.4;
/// The eye notices the pointer within this many points.
const NOTICE: f64 = 280.0;
/// The small button that puts the bead into the menu bar. The wide, almost clear ring
/// around it is there to be pressed: macOS lets clicks through where nothing is drawn.
const CLOSE: &str = r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="-4 -4 24 24" width="32" height="32"><circle cx="8" cy="8" r="11.800" fill="#0b1433" fill-opacity=".07"/><circle cx="8" cy="8" r="7.500" fill="#0b1433" fill-opacity=".86"/><circle cx="8" cy="8" r="7.200" fill="none" stroke="#fff" stroke-opacity=".35" stroke-width=".6"/><path d="M5.500 5.500l5 5M10.500 5.500l-5 5" stroke="#fff" stroke-width="1.500" stroke-linecap="round"/></svg>"##;
const CLOSE_SIZE: f64 = 32.0;
/// The small button shows itself when the pointer comes this near to the eye.
const NEAR: f64 = 130.0;
/// The eye of a bead that is stroked: wide, with light in it.
const HAPPY: &str = r##"<circle cx="54.200" cy="57" r="21" fill="#58b8f0"/><circle cx="54.200" cy="57.500" r="14.500" fill="#070a14"/><circle cx="60" cy="51" r="5.200" fill="#fff"/><circle cx="48.500" cy="63.500" r="2.600" fill="#fff" fill-opacity=".9"/><circle cx="59.500" cy="65" r="1.300" fill="#fff" fill-opacity=".75"/>"##;
/// So many turns of the pointer over the glass, within so many seconds, are a stroke.
const STROKE: (usize, f64) = (4, 1.1);
/// How far it may be pulled past the length of the cord.
const STRETCH: f64 = 110.0;

/// Where and how large the bead hangs. `x` is from the left of the display.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Hang {
    pub x: f64,
    pub cord: f64,
    pub size: f64,
}

impl Hang {
    pub const CORD: f64 = 24.0;

    pub fn new(x: f64, size: BeadSize) -> Self {
        let (cord, size) = match size {
            BeadSize::Small => (18.0, 0.42),
            BeadSize::Normal => (Self::CORD, 0.58),
            BeadSize::Large => (32.0, 0.86),
        };
        Self { x, cord, size }
    }

    /// From the menu bar to the lowest point of the glass.
    pub fn bottom(&self) -> f64 {
        self.cord + (BOX.1 + BOX.3) * self.size
    }
}

pub struct Events {
    pub click: Box<dyn Fn()>,
    pub drop: Box<dyn Fn(PathBuf)>,
    /// The glass hit something, with this loudness.
    pub knock: Box<dyn Fn(f32)>,
    /// The small button was pressed: into the menu bar.
    pub tuck: Box<dyn Fn()>,
    pub menu: Box<dyn Fn()>,
}

pub struct Bead {
    panel: Retained<Panel>,
    view: Retained<TouchView>,
    glass: Retained<CALayer>,
    eye: Retained<CALayer>,
    close: Retained<CALayer>,
    /// A small lip under the notch that the cord is tied to.
    lip: Retained<CAShapeLayer>,
    cord: [Retained<CAShapeLayer>; 3],
    desk: Cell<Desk>,
    swing: RefCell<Swing>,
    pull: RefCell<Option<Pull>>,
    /// The panel, which the bead bounces off. Relative to the display.
    wall: Cell<Option<CGRect>>,
    /// Top left of the window, relative to the display.
    corner: Cell<CGPoint>,
    /// Where it hangs when nobody touches it. A pointer over it lifts it a little.
    home: Cell<Hang>,
    /// Where the iris is, from the middle of the eye.
    gaze: Cell<(f64, f64)>,
    over: Cell<bool>,
    /// The pointer is near enough to show the small button.
    near: Cell<bool>,
    /// Which way the pointer goes over the glass, and when it turned.
    turns: RefCell<(f64, Vec<f64>)>,
    /// Counts the times it was made happy. `None` when it is calm.
    joy: Cell<Option<u32>>,
    me: Weak<Self>,
    /// The pointer went down on the small button.
    closing: Cell<bool>,
    /// The last place of the pointer and when, to know how fast it arrives.
    seen: Cell<(f64, f64, f64)>,
    live: Cell<bool>,
    follows: Cell<bool>,
    /// Changes when the breeze is turned on or off, so that old timers do nothing.
    weather: Cell<u32>,
    shown: Cell<bool>,
    events: Events,
}

struct Pull {
    grip: CGPoint,
    start: CGPoint,
    moved: bool,
    trail: Vec<(f64, f64, f64)>,
}

impl Bead {
    pub fn new(mtm: MainThreadMarker, desk: Desk, hang: Hang, events: Events) -> Rc<Self> {
        let bead = Rc::new_cyclic(|me: &Weak<Self>| {
            let (me, own) = (me.clone(), me.clone());
            let view = TouchView::new(mtm, move |input| {
                if let Some(bead) = me.upgrade() {
                    bead.input(input);
                }
            });
            let panel = Panel::floating(mtm, &view, 2);
            let colors = [(0x8e, 0x1c, 0x13), (0xc2, 0x2f, 0x22), (0xe2, 0x54, 0x3f)];
            let cord = colors.map(|(r, g, b)| {
                let layer = CAShapeLayer::new();
                let color = NSColor::colorWithSRGBRed_green_blue_alpha(r as f64 / 255.0, g as f64 / 255.0, b as f64 / 255.0, 1.0);
                layer.setStrokeColor(Some(&color.CGColor()));
                layer.setFillColor(None);
                layer.setLineCap(unsafe { kCALineCapRound });
                layer.setContentsScale(desk.scale);
                view.base().addSublayer(&layer);
                layer
            });
            let lip = CAShapeLayer::new();
            lip.setFillColor(Some(&NSColor::blackColor().CGColor()));
            lip.setContentsScale(desk.scale);
            view.base().addSublayer(&lip);
            // The cord comes from behind the notch, so nothing shows above it.
            view.base().setMasksToBounds(true);
            let glass = CALayer::new();
            glass.setAnchorPoint(CGPoint::new((50.0 - BOX.0) / BOX.2, -BOX.1 / BOX.3));
            // A soft shadow, so that the glass hangs in front of the screen and not on it.
            glass.setShadowOpacity(0.32);
            glass.setShadowRadius(4.0);
            glass.setShadowOffset(CGSize::new(0.0, 3.0));
            view.base().addSublayer(&glass);
            let eye = CALayer::new();
            eye.setAnchorPoint(CGPoint::new((EYE.0 - BOX.0) / BOX.2, (EYE.1 - BOX.1) / BOX.3));
            glass.addSublayer(&eye);
            let close = CALayer::new();
            close.setOpacity(0.0);
            close.setBounds(rect(0.0, 0.0, CLOSE_SIZE, CLOSE_SIZE));
            set_image(&close, &svg(CLOSE), desk.scale);
            view.base().addSublayer(&close);
            view.accept_files();
            view.track_pointer();
            view.set_cursor(NSCursor::pointingHandCursor());
            Self {
                panel,
                view,
                glass,
                eye,
                close,
                lip,
                cord,
                desk: Cell::new(desk),
                swing: RefCell::new(Swing::new(hang)),
                pull: RefCell::default(),
                wall: Cell::default(),
                corner: Cell::new(CGPoint::new(0.0, 0.0)),
                home: Cell::new(hang),
                gaze: Cell::default(),
                over: Cell::default(),
                near: Cell::default(),
                turns: RefCell::default(),
                joy: Cell::default(),
                me: own,
                closing: Cell::default(),
                seen: Cell::default(),
                live: Cell::default(),
                follows: Cell::new(true),
                weather: Cell::default(),
                shown: Cell::new(true),
                events,
            }
        });
        at_once(|| set_image(&bead.glass, &svg(&without_eye()), desk.scale * 1.5));
        bead.set_live(false);
        bead.settle();
        bead.panel.orderFrontRegardless();
        bead
    }

    /// The pupil turns red while recording.
    pub fn set_live(&self, live: bool) {
        self.live.set(live);
        self.count(None);
    }

    /// Shows a number in the eye before a recording starts, or the pupil again.
    pub fn count(&self, number: Option<u32>) {
        self.joy.set(None);
        let drawing = match number {
            Some(number) => number_eye(number),
            None => only_eye(if self.live.get() { LIVE } else { CALM }),
        };
        at_once(|| set_image(&self.eye, &svg(&drawing), self.desk.get().scale * 1.5));
        if number.is_some() && !reduce_motion() && self.shown.get() {
            // Every number gives the cord a little tug.
            self.swing.borrow_mut().vy += 90.0;
            self.wake(false);
        }
    }

    /// Whether the eye follows the pointer.
    pub fn set_follows(&self, follows: bool) {
        self.follows.set(follows);
        if !follows {
            self.gaze_at((0.0, 0.0));
        }
    }

    /// A light breeze once in a while. One timer waits for it, and nothing else.
    pub fn set_breeze(self: &Rc<Self>, on: bool) {
        self.weather.set(self.weather.get() + 1);
        if on {
            self.wait_for_breeze(self.weather.get());
        }
    }

    fn wait_for_breeze(self: &Rc<Self>, weather: u32) {
        let me = Rc::downgrade(self);
        after(Duration::from_secs_f64(50.0 + 130.0 * chance()), move || {
            let Some(bead) = me.upgrade() else { return };
            if bead.weather.get() != weather {
                return;
            }
            bead.breeze();
            bead.wait_for_breeze(weather);
        });
    }

    fn breeze(&self) {
        let seen = self.panel.occlusionState().contains(NSWindowOcclusionState::Visible);
        if !self.shown.get() || !seen || reduce_motion() || self.pull.borrow().is_some() {
            return;
        }
        let side = if chance() < 0.5 { -1.0 } else { 1.0 };
        self.swing.borrow_mut().gust = Gust { force: side * (110.0 + 150.0 * chance()), length: 1.6 + chance(), age: 0.0 };
        self.wake(false);
    }

    /// Takes the bead off the screen, or hangs it up again.
    pub fn set_shown(&self, shown: bool) {
        if self.shown.replace(shown) == shown {
            return;
        }
        if shown {
            // It drops in from behind the menu bar.
            let mut swing = self.swing.borrow_mut();
            swing.rest();
            if !reduce_motion() {
                (swing.y, swing.vx) = (-swing.now.size * 90.0, 60.0);
            }
            drop(swing);
            self.panel.orderFrontRegardless();
            if reduce_motion() { self.settle() } else { self.wake(true) }
        } else {
            self.leave();
            self.settle();
            self.panel.orderOut(None);
        }
    }

    /// The pointer is somewhere on the screen.
    pub fn look(&self, at: CGPoint) {
        if !self.shown.get() {
            return;
        }
        let at = self.local(at);
        let now = crate::capture::now();
        let (then, x, _) = self.seen.replace((now, at.x, at.y));
        let (dx, dy, size, turn) = {
            let s = self.swing.borrow();
            let (cx, cy) = s.middle(EYE.1);
            (at.x - cx, at.y - cy, s.now.size, s.turn)
        };
        let far = dx.hypot(dy);
        if self.follows.get() {
            self.gaze_at(if far < NOTICE { gaze(dx, dy, turn) } else { (0.0, 0.0) });
        }
        let pulled = self.pull.borrow().is_some();
        let near = !pulled && (far < NEAR || self.on_close(at));
        if self.near.replace(near) != near {
            gently(0.16, || self.close.setOpacity(if near { 1.0 } else { 0.0 }));
        }
        let over = far < 47.0 * size || self.on_close(at);
        if over && !pulled && self.is_stroke(at.x - x, now) {
            self.rejoice();
        }
        if over && self.pull.borrow().is_none() {
            // Again and again: the app in front sets its own cursor too.
            NSCursor::pointingHandCursor().set();
        }
        if over && !self.over.get() {
            self.over.set(true);
            let speed = if now - then < 0.1 { (at.x - x) / (now - then).max(0.004) } else { 0.0 };
            self.greet(speed);
        } else if !over && self.pull.borrow().is_none() {
            self.leave();
        }
    }

    /// The pointer goes to and fro over the glass, quickly.
    fn is_stroke(&self, dx: f64, now: f64) -> bool {
        let (way, turns) = &mut *self.turns.borrow_mut();
        stroked(way, turns, dx, now)
    }

    /// It likes that: the eye grows wide and bright, and the bead hops. Never while
    /// something is recorded, when only the red eye may speak.
    fn rejoice(&self) {
        if self.live.get() {
            return;
        }
        let times = self.joy.get().unwrap_or(0) + 1;
        if self.joy.replace(Some(times)).is_none() {
            let header = CALM.find('>').map_or(0, |i| i + 1);
            let eye = svg(&format!("{}{HAPPY}</svg>", &CALM[..header]));
            at_once(|| set_image(&self.eye, &eye, self.desk.get().scale * 1.5));
            crate::system::tap();
            if !reduce_motion() {
                let home = self.home.get();
                let mut swing = self.swing.borrow_mut();
                swing.goal = Hang { cord: home.cord + 2.0, size: home.size * 1.16, ..home };
                swing.vy -= 170.0;
                drop(swing);
                self.wake(false);
            }
        }
        let me = self.me.clone();
        after(Duration::from_millis(1300), move || {
            // A later stroke has its own end, and a recording may have begun.
            if let Some(bead) = me.upgrade().filter(|b| b.joy.get() == Some(times)) {
                bead.count(None);
                if bead.over.get() && !reduce_motion() {
                    let home = bead.home.get();
                    bead.swing.borrow_mut().goal = Hang { cord: home.cord + 2.0, size: home.size * 1.07, ..home };
                    bead.wake(false);
                }
            }
        });
    }

    /// The glass comes a little closer, the pupil widens, and it swings along with
    /// the pointer that brushed it.
    fn greet(&self, speed: f64) {
        crate::view::cursor_in_background();
        NSCursor::pointingHandCursor().set();
        crate::system::tap();
        gently(0.22, || self.eye.setTransform(CATransform3D::new_scale(1.13, 1.13, 1.0)));
        let home = self.home.get();
        let mut swing = self.swing.borrow_mut();
        swing.goal = Hang { cord: home.cord + 2.0, size: home.size * 1.07, ..home };
        if reduce_motion() {
            drop(swing);
            return self.settle();
        }
        swing.vx += (speed * 0.16).clamp(-190.0, 190.0);
        drop(swing);
        self.wake(false);
    }

    fn leave(&self) {
        if !self.over.replace(false) {
            return;
        }
        NSCursor::arrowCursor().set();
        gently(0.3, || self.eye.setTransform(CATransform3D::new_scale(1.0, 1.0, 1.0)));
        self.swing.borrow_mut().goal = self.home.get();
        if reduce_motion() { self.settle() } else { self.wake(false) }
    }

    fn gaze_at(&self, gaze: (f64, f64)) {
        if self.gaze.replace(gaze) != gaze {
            gently(if gaze == (0.0, 0.0) { 0.4 } else { 0.12 }, || self.place_eye());
        }
    }

    fn place_eye(&self) {
        let (size, gaze) = (self.swing.borrow().now.size, self.gaze.get());
        self.eye.setPosition(CGPoint::new((EYE.0 - BOX.0 + gaze.0) * size, (EYE.1 - BOX.1 + gaze.1) * size));
    }

    /// The middle of the small button: beside the hole of the glass.
    fn close_place(&self) -> CGPoint {
        let home = self.home.get();
        CGPoint::new(home.x + 36.0 * home.size + 8.0, home.cord + 13.0 * home.size)
    }

    fn on_close(&self, at: CGPoint) -> bool {
        let place = self.close_place();
        self.near.get() && (at.x - place.x).hypot(at.y - place.y) < CLOSE_SIZE / 2.0
    }

    pub fn set_label(&self, label: &str) {
        self.view.describe(unsafe { NSAccessibilityButtonRole }, label);
    }

    pub fn set_wall(&self, wall: Option<CGRect>) {
        self.wall.set(wall);
    }

    /// Moves the bead to another place, swinging there unless motion is reduced.
    pub fn hang(&self, desk: Desk, hang: Hang) {
        let moved = self.desk.replace(desk) != desk;
        let from = self.home.replace(hang);
        if !moved && from == hang {
            return;
        }
        self.over.set(false);
        self.near.set(false);
        gently(0.1, || self.close.setOpacity(0.0));
        self.swing.borrow_mut().goal = hang;
        if moved || reduce_motion() || !self.shown.get() { self.settle() } else { self.wake(true) }
    }

    pub fn is_shown(&self) -> bool {
        self.panel.isVisible()
    }

    fn input(&self, input: Input) {
        match input {
            Input::Down(at) if self.on_close(self.local(at)) => self.closing.set(true),
            Input::Up(at) if self.closing.replace(false) => {
                if self.on_close(self.local(at)) {
                    (self.events.tuck)();
                }
            }
            Input::Down(at) => {
                let swing = self.swing.borrow();
                let at = self.local(at);
                let grip = CGPoint::new(at.x - swing.x, at.y - swing.y);
                *self.pull.borrow_mut() = Some(Pull { grip, start: at, moved: false, trail: Vec::new() });
                drop(swing);
                NSCursor::closedHandCursor().set();
                gently(0.08, || self.eye.setTransform(CATransform3D::new_scale(0.94, 0.94, 1.0)));
            }
            Input::Drag(_) if self.closing.get() => {}
            Input::Drag(at) => {
                self.drag(self.local(at));
                NSCursor::closedHandCursor().set();
            }
            Input::Up(_) => self.release(),
            Input::Press => (self.events.click)(),
            Input::Menu => (self.events.menu)(),
            Input::Drop(path) => (self.events.drop)(path),
            Input::Frame(seconds) => self.frame(seconds),
            Input::Move(_) | Input::Key { .. } => {}
        }
    }

    /// From the main display to our display, counted from below the menu bar.
    fn local(&self, at: CGPoint) -> CGPoint {
        let desk = self.desk.get();
        CGPoint::new(at.x - desk.frame.origin.x, at.y - desk.frame.origin.y - desk.bar)
    }

    fn drag(&self, at: CGPoint) {
        let mut pull = self.pull.borrow_mut();
        let Some(pull) = &mut *pull else { return };
        if !pull.moved && (at.x - pull.start.x).hypot(at.y - pull.start.y) <= 5.0 {
            return;
        }
        if !pull.moved {
            crate::system::tap();
            self.near.set(false);
            gently(0.12, || self.close.setOpacity(0.0));
        }
        pull.moved = true;
        self.wake(true);
        let mut swing = self.swing.borrow_mut();
        let (mut x, mut y) = (at.x - pull.grip.x - swing.now.x, (at.y - pull.grip.y).max(-26.0));
        let length = x.hypot(y);
        if length > swing.now.cord {
            // The further it goes, the harder it gets.
            let reach = swing.now.cord + STRETCH * (1.0 - (-(length - swing.now.cord) / 130.0).exp());
            (x, y) = (x * reach / length, y * reach / length);
        }
        (swing.x, swing.y) = (swing.now.x + x, y);
        (swing.vx, swing.vy, swing.held) = (0.0, 0.0, true);
        let place = (crate::capture::now(), swing.x, swing.y);
        pull.trail.push(place);
        if pull.trail.len() > 6 {
            pull.trail.remove(0);
        }
    }

    fn release(&self) {
        let Some(pull) = self.pull.borrow_mut().take() else { return };
        NSCursor::pointingHandCursor().set();
        gently(0.2, || self.eye.setTransform(CATransform3D::new_scale(1.13, 1.13, 1.0)));
        if !pull.moved {
            return (self.events.click)();
        }
        let mut swing = self.swing.borrow_mut();
        swing.held = false;
        if let (Some(a), Some(b)) = (pull.trail.first(), pull.trail.last()) {
            let time = b.0 - a.0;
            if time > 0.004 && crate::capture::now() - b.0 < 0.09 {
                swing.vx = ((b.1 - a.1) / time).clamp(-1500.0, 1500.0);
                swing.vy = ((b.2 - a.2) / time).clamp(-1500.0, 1500.0);
            }
        }
        drop(swing);
        if reduce_motion() { self.settle() } else { self.wake(true) }
    }

    /// Starts to move. `far` is for a pull or a new place, which need the whole width.
    /// A breeze stays near, and leaves the screen around it alone.
    fn wake(&self, far: bool) {
        let desk = self.desk.get();
        let wide = self.corner.get().x == 0.0;
        if far || !wide {
            self.window(if far {
                rect(0.0, 0.0, desk.frame.size.width, 620.0)
            } else {
                let home = self.home.get();
                let half = BOX.2 * home.size / 2.0 + 60.0;
                rect((home.x - half).max(1.0), 0.0, half * 2.0, home.bottom() + 40.0)
            });
        }
        self.draw();
        self.view.animate(true);
    }

    fn frame(&self, seconds: f64) {
        let mut hardest = 0.0f64;
        let desk = self.desk.get();
        let room = (desk.frame.size.width, desk.frame.size.height - desk.bar);
        let resting = {
            let mut swing = self.swing.borrow_mut();
            let seconds = seconds.clamp(0.001, 0.034);
            let steps = (seconds * 300.0).ceil();
            for _ in 0..steps as usize {
                hardest = hardest.max(swing.step(seconds / steps, room, self.wall.get()));
            }
            swing.is_resting()
        };
        if hardest > 240.0 {
            (self.events.knock)((hardest / 1900.0).min(0.7) as f32);
        }
        if resting && self.pull.borrow().is_none() { self.settle() } else { self.draw() }
    }

    /// Stops drawing and makes the window as small as the bead, so that the menu
    /// bar and everything else around it can be clicked.
    fn settle(&self) {
        self.view.animate(false);
        let box_ = {
            let mut swing = self.swing.borrow_mut();
            swing.rest();
            let size = swing.now.size;
            // The small button is part of it.
            let width = (BOX.2 * size + 24.0).max((36.0 * size + 8.0 + CLOSE_SIZE / 2.0) * 2.0 + 4.0);
            CGRect::new(
                CGPoint::new((swing.x - width / 2.0).round(), 0.0),
                CGSize::new(width, swing.y + (BOX.1 + BOX.3) * size + 10.0),
            )
        };
        self.window(box_);
        self.draw();
    }

    fn window(&self, part: CGRect) {
        let desk = self.desk.get();
        self.corner.set(part.origin);
        let origin = CGPoint::new(desk.frame.origin.x + part.origin.x, desk.frame.origin.y + desk.bar + part.origin.y);
        self.panel.place(CGRect::new(origin, part.size));
    }

    fn draw(&self) {
        let swing = self.swing.borrow();
        let corner = self.corner.get();
        let size = swing.now.size;
        at_once(|| {
            let bounds = CGSize::new(BOX.2 * size, BOX.3 * size);
            self.glass.setBounds(CGRect::new(CGPoint::new(0.0, 0.0), bounds));
            self.glass.setPosition(CGPoint::new(swing.x - corner.x, swing.y - corner.y));
            self.glass.setTransform(CATransform3D::new_rotation(swing.turn, 0.0, 0.0, 1.0));
            let round = rect((6.5 - BOX.0) * size, (8.0 - BOX.1) * size, 87.0 * size, 88.0 * size);
            let shadow = unsafe { CGPath::with_ellipse_in_rect(round, std::ptr::null()) };
            self.glass.setShadowPath(Some(&shadow));
            self.eye.setBounds(CGRect::new(CGPoint::new(0.0, 0.0), bounds));
            self.place_eye();
            let place = self.close_place();
            self.close.setPosition(CGPoint::new(place.x - corner.x, place.y - corner.y));
            let desk = self.desk.get();
            let home = self.home.get().x;
            let tied = desk.notch && (home - desk.frame.size.width / 2.0).abs() < 1.0;
            self.lip.setHidden(!tied);
            self.lip.setPath(Some(&lip(home - corner.x, 0.8 + size * 0.35)));
            let width = 1.0 + (size - 0.58) * 0.9;
            for ((layer, path), line) in self.cord.iter().zip(swing.cord(corner, width)).zip([6.6, 2.5, 2.5]) {
                layer.setPath(Some(&path));
                layer.setLineWidth(line * width);
            }
        });
    }
}

/// The notch reaches down a little where the cord is tied, with the same soft corners.
fn lip(x: f64, k: f64) -> CFRetained<CGMutablePath> {
    let path = CGMutablePath::new();
    let p = |dx: f64, y: f64| (x + dx * k, y * k);
    unsafe {
        let none = std::ptr::null();
        let curve = |a: (f64, f64), b: (f64, f64), c: (f64, f64)| {
            CGMutablePath::add_curve_to_point(Some(&path), none, a.0, a.1, b.0, b.1, c.0, c.1);
        };
        CGMutablePath::move_to_point(Some(&path), none, x - 17.0 * k, 0.0);
        curve(p(-10.0, 0.0), p(-9.5, 1.5), p(-8.0, 4.2));
        curve(p(-6.8, 6.6), p(-5.0, 7.4), p(0.0, 7.4));
        curve(p(5.0, 7.4), p(6.8, 6.6), p(8.0, 4.2));
        curve(p(9.5, 1.5), p(10.0, 0.0), p(17.0, 0.0));
        CGMutablePath::close_subpath(Some(&path));
    }
    path
}

/// Notes a move over the glass. True when it has turned often enough, quickly enough.
fn stroked(way: &mut f64, turns: &mut Vec<f64>, dx: f64, now: f64) -> bool {
    turns.retain(|then| now - then < STROKE.1);
    // A hand that rests on the mouse trembles.
    if dx.abs() < 1.5 || dx.signum() == *way {
        return false;
    }
    if *way != 0.0 {
        turns.push(now);
    }
    *way = dx.signum();
    turns.len() >= STROKE.0
}

/// The drawing without its iris and pupil, which move on their own.
fn without_eye() -> String {
    let (start, end) = eye_part(CALM);
    format!("{}{}", &CALM[..start], &CALM[end..])
}

fn only_eye(drawing: &str) -> String {
    let (start, end) = eye_part(drawing);
    let header = drawing.find('>').map_or(0, |i| i + 1);
    format!("{}{}</svg>", &drawing[..header], &drawing[start..end])
}

fn eye_part(drawing: &str) -> (usize, usize) {
    let start = drawing.find("<g class=\"ey\">").expect("the drawing has an eye");
    (start, start + drawing[start..].find("</g>").expect("the group ends") + 4)
}

/// A red iris with a number, in lines so that no font is needed.
fn number_eye(number: u32) -> String {
    let lines = match number {
        1 => "M49.500 52.500L55.500 48V66.500",
        2 => "M47.500 53C48 46.500 60.500 46.500 60.500 53C60.500 58 50 61.500 47.500 66.500H61",
        3 => "M47.500 48.500H60L52.500 55.500C64 55 63 66.500 54 66.500C50.500 66.500 48 65 47 63",
        4 => "M56.500 66.500V48L46.500 61H61.500",
        _ => "M60 48.500H49.500L48.500 56.500C61 52.500 64 66.500 53.500 66.500C50.500 66.500 48.500 65.500 47 63.500",
    };
    let header = CALM.find('>').map_or(0, |i| i + 1);
    let line = "fill=\"none\" stroke=\"#fff\" stroke-width=\"4.200\" stroke-linecap=\"round\" stroke-linejoin=\"round\"";
    format!("{}<circle cx=\"54.200\" cy=\"57\" r=\"18\" fill=\"#d1301f\"/><path d=\"{lines}\" {line}/></svg>", &CALM[..header])
}

/// Where the iris goes for a pointer that is this far from the eye. The nearer the
/// pointer, the smaller the move, so the eye does not jump as it crosses the middle.
fn gaze(dx: f64, dy: f64, turn: f64) -> (f64, f64) {
    let far = dx.hypot(dy);
    if far < 1.0 {
        return (0.0, 0.0);
    }
    let reach = GAZE * (far / 70.0).min(1.0);
    let (x, y) = (dx / far * reach, dy / far * reach);
    // The glass may be turned; the eye still looks at the same place.
    (x * turn.cos() + y * turn.sin(), y * turn.cos() - x * turn.sin())
}

/// A number from 0 to 1 that is good enough for the weather.
fn chance() -> f64 {
    let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_micros());
    (now.wrapping_mul(0x9e37_79b9_7f4a_7c15) >> 20 & 0xffff) as f64 / 65535.0
}

/// A push of air that rises and falls.
#[derive(Clone, Copy, Default)]
struct Gust {
    force: f64,
    length: f64,
    age: f64,
}

impl Gust {
    fn is_over(&self) -> bool {
        self.age >= self.length
    }

    fn blow(&mut self, h: f64) -> f64 {
        if self.is_over() {
            return 0.0;
        }
        self.age += h;
        let part = (self.age / self.length).min(1.0) * std::f64::consts::PI;
        // Two puffs in one: real air is never even.
        self.force * part.sin() * (0.75 + 0.25 * (part * 5.0).sin())
    }
}

/// A weight on an elastic cord. Counted from below the menu bar.
struct Swing {
    now: Hang,
    goal: Hang,
    x: f64,
    y: f64,
    vx: f64,
    vy: f64,
    turn: f64,
    spin: f64,
    held: bool,
    gust: Gust,
}

impl Swing {
    const PULL: f64 = 2500.0;
    const SPRING: f64 = 900.0;

    fn new(hang: Hang) -> Self {
        let mut swing = Self {
            now: hang,
            goal: hang,
            x: 0.0,
            y: 0.0,
            vx: 0.0,
            vy: 0.0,
            turn: 0.0,
            spin: 0.0,
            held: false,
            gust: Gust::default(),
        };
        swing.rest();
        swing
    }

    fn rest(&mut self) {
        self.now = self.goal;
        (self.x, self.y) = (self.now.x, self.now.cord + Self::PULL / Self::SPRING);
        (self.vx, self.vy, self.turn, self.spin) = (0.0, 0.0, 0.0, 0.0);
    }

    fn is_resting(&self) -> bool {
        let moving = self.vx.abs() + self.vy.abs() + self.spin.abs() * 30.0;
        let going = (self.goal.x - self.now.x).abs() + (self.goal.cord - self.now.cord).abs();
        !self.held && self.gust.is_over() && moving + going + (self.goal.size - self.now.size).abs() * 90.0 < 1.6
    }

    /// Where a point of the drawing is that lies straight below the hole.
    fn middle(&self, below: f64) -> (f64, f64) {
        let below = below * self.now.size;
        (self.x - self.turn.sin() * below, self.y + self.turn.cos() * below)
    }

    /// Moves on by `h` seconds. Returns the speed of the hardest hit.
    fn step(&mut self, h: f64, room: (f64, f64), wall: Option<CGRect>) -> f64 {
        let ease = 1.0 - (-h * 6.5).exp();
        self.now.x += (self.goal.x - self.now.x) * ease;
        self.now.cord += (self.goal.cord - self.now.cord) * ease;
        self.now.size += (self.goal.size - self.now.size) * ease;

        let (dx, dy) = (self.x - self.now.x, self.y);
        let length = dx.hypot(dy).max(1e-6);
        let (nx, ny) = (dx / length, dy / length);
        if !self.held {
            let (mut fx, mut fy) = (self.gust.blow(h), Self::PULL);
            if length > self.now.cord {
                let force = Self::SPRING * (length - self.now.cord) + 16.0 * (self.vx * nx + self.vy * ny);
                fx -= nx * force;
                fy -= ny * force;
            }
            // Glass is heavy: it swings a few times before the air stops it.
            let drag = (-1.7 * h).exp();
            self.vx = (self.vx + fx * h) * drag;
            self.vy = (self.vy + fy * h) * drag;
            self.x += self.vx * h;
            self.y += self.vy * h;
        }
        let wanted = if length > self.now.cord * 0.8 { -dx.atan2(dy.max(1.0)) } else { 0.0 };
        self.spin += ((wanted - self.turn) * 190.0 - self.spin * 11.0) * h;
        self.turn += self.spin * h;
        if self.held {
            return 0.0;
        }

        let radius = 43.5 * self.now.size;
        let mut hardest = 0.0f64;
        let mut push = |s: &mut Self, nx: f64, ny: f64, depth: f64| {
            s.x += nx * depth;
            s.y += ny * depth;
            let speed = s.vx * nx + s.vy * ny;
            if speed < 0.0 {
                hardest = hardest.max(-speed);
                s.vx -= 1.48 * speed * nx;
                s.vy -= 1.48 * speed * ny;
                s.spin -= nx * speed * 0.012;
            }
        };
        let center = |s: &Self| s.middle(52.0);
        let (_, y) = center(self);
        if y - radius < 0.0 {
            push(self, 0.0, 1.0, radius - y);
        }
        if y + radius > room.1 {
            push(self, 0.0, -1.0, y + radius - room.1);
        }
        let (x, _) = center(self);
        if x - radius < 0.0 {
            push(self, 1.0, 0.0, radius - x);
        }
        if x + radius > room.0 {
            push(self, -1.0, 0.0, x + radius - room.0);
        }
        if let Some(wall) = wall {
            let (x, y) = center(self);
            let near_x = x.clamp(wall.origin.x, wall.origin.x + wall.size.width);
            let near_y = y.clamp(wall.origin.y, wall.origin.y + wall.size.height);
            let gap = (x - near_x).hypot(y - near_y);
            if gap < radius && gap > 0.01 {
                push(self, (x - near_x) / gap, (y - near_y) / gap, radius - gap);
            }
        }
        hardest
    }

    /// The cord and the two strands braided over it.
    fn cord(&self, corner: CGPoint, w: f64) -> [CFRetained<CGMutablePath>; 3] {
        let a = (self.now.x - corner.x, -4.0 - corner.y);
        let z = (self.x - corner.x, self.y - corner.y);
        let length = (z.0 - a.0).hypot(self.y);
        let slack = (self.now.cord - length).max(0.0);
        let c = ((a.0 + z.0) / 2.0 + slack * 0.75, (a.1 + z.1) / 2.0 + slack * 0.25);
        let at = |t: f64| {
            let (p, q, r) = ((1.0 - t) * (1.0 - t), 2.0 * t * (1.0 - t), t * t);
            (p * a.0 + q * c.0 + r * z.0, p * a.1 + q * c.1 + r * z.1)
        };
        let core = CGMutablePath::new();
        let left = CGMutablePath::new();
        let right = CGMutablePath::new();
        unsafe {
            CGMutablePath::move_to_point(Some(&core), std::ptr::null(), a.0, a.1);
            CGMutablePath::add_quad_curve_to_point(Some(&core), std::ptr::null(), c.0, c.1, z.0, z.1);
            let knots = ((length + slack) / (3.7 * w)).round().max(4.0) as usize;
            for i in 0..=knots {
                let t = i as f64 / knots as f64;
                let (p, next, before) = (at(t), at((t + 0.02).min(1.0)), at((t - 0.02).max(0.0)));
                let l = (next.0 - before.0).hypot(next.1 - before.1).max(1e-6);
                let (tx, ty) = ((next.0 - before.0) / l, (next.1 - before.1) / l);
                let mark =
                    |across: f64, along: f64| (p.0 - ty * across * w + tx * along * w, p.1 + tx * across * w + ty * along * w);
                for (path, from, to) in [(&left, mark(2.6, -2.4), mark(-0.3, 1.4)), (&right, mark(-2.6, -0.6), mark(0.3, 3.2))] {
                    CGMutablePath::move_to_point(Some(path), std::ptr::null(), from.0, from.1);
                    CGMutablePath::add_line_to_point(Some(path), std::ptr::null(), to.0, to.1);
                }
            }
        }
        [core, right, left]
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const REST: Hang = Hang { x: 500.0, cord: Hang::CORD, size: 0.58 };
    const ROOM: (f64, f64) = (1000.0, 700.0);

    fn run(swing: &mut Swing, wall: Option<CGRect>) -> (f64, f64) {
        let (mut time, mut hardest) = (0.0, 0.0f64);
        while !swing.is_resting() {
            hardest = hardest.max(swing.step(1.0 / 300.0, ROOM, wall));
            time += 1.0 / 300.0;
            assert!(time < 12.0, "never comes to rest");
        }
        (time, hardest)
    }

    #[test]
    fn starts_at_rest_and_stays() {
        let mut swing = Swing::new(REST);
        let y = swing.y;
        for _ in 0..3000 {
            swing.step(1.0 / 300.0, ROOM, None);
        }
        assert!(swing.is_resting());
        assert!((swing.y - y).abs() < 0.05 && swing.x == 500.0);
    }

    #[test]
    fn comes_to_rest_after_a_pull() {
        let mut swing = Swing::new(REST);
        (swing.x, swing.y, swing.vx) = (590.0, 90.0, 800.0);
        run(&mut swing, None);
        assert!((swing.x - 500.0).abs() < 2.0);
    }

    #[test]
    fn a_breeze_moves_it_a_little_and_ends() {
        for force in [-260.0, 110.0, 260.0] {
            let mut swing = Swing::new(REST);
            swing.gust = Gust { force, length: 2.0, age: 0.0 };
            let mut widest = 0.0f64;
            let mut time = 0.0;
            while !swing.is_resting() {
                swing.step(1.0 / 300.0, ROOM, None);
                widest = widest.max((swing.x - 500.0).abs());
                time += 1.0 / 300.0;
                assert!(time < 10.0, "the breeze never ends");
            }
            assert!((0.5..12.0).contains(&widest), "{widest}");
        }
    }

    #[test]
    fn the_eye_looks_at_the_pointer_and_stays_in_the_white() {
        let (x, y) = gaze(200.0, 0.0, 0.0);
        assert!((x - GAZE).abs() < 1e-9 && y.abs() < 1e-9);
        let near = gaze(-7.0, 0.0, 0.0);
        assert!(near.0 < 0.0 && near.0 > -1.0);
        // A quarter turn of the glass: what is right on the screen is up on the glass.
        let (x, y) = gaze(200.0, 0.0, std::f64::consts::FRAC_PI_2);
        assert!(x.abs() < 1e-9 && (y + GAZE).abs() < 1e-9);
    }

    #[test]
    fn a_quick_stroke_makes_it_happy_and_a_slow_one_does_not() {
        let stroke = |pause: f64| {
            let (mut way, mut turns) = (0.0, Vec::new());
            (0..8).any(|i| stroked(&mut way, &mut turns, if i % 2 == 0 { 9.0 } else { -9.0 }, i as f64 * pause))
        };
        assert!(stroke(0.12) && !stroke(0.5));
        let (mut way, mut turns) = (0.0, Vec::new());
        assert!(!(0..40).any(|i| stroked(&mut way, &mut turns, if i % 2 == 0 { 1.0 } else { -1.0 }, i as f64 * 0.02)));
        svg(&format!("{}{HAPPY}</svg>", &CALM[..CALM.find('>').unwrap() + 1]));
    }

    #[test]
    fn the_eye_is_cut_out_of_both_drawings() {
        assert!(!without_eye().contains("class=\"ey\""));
        assert!(only_eye(LIVE).contains("#d1301f") && !only_eye(CALM).contains("#d1301f"));
        for number in 1..=5 {
            svg(&number_eye(number));
        }
        svg(CLOSE);
    }

    #[test]
    fn hits_the_panel_and_does_not_enter_it() {
        let wall = crate::view::rect(328.0, 96.0, 344.0, 380.0);
        let mut swing = Swing::new(REST);
        (swing.y, swing.vy) = (20.0, 1400.0);
        let (_, hardest) = run(&mut swing, Some(wall));
        assert!(hardest > 240.0);
        assert!(swing.y + (52.0 + 43.5) * swing.now.size <= 97.0);
    }
}
