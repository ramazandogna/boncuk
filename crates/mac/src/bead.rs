//! The bead on its cord. It moves when it is touched, and once in a while when a
//! breeze goes by. In between nothing runs: the eye follows the pointer only when
//! macOS says that the pointer has moved.

use std::cell::{Cell, RefCell};
use std::path::PathBuf;
use std::rc::{Rc, Weak};
use std::time::Duration;

pub use boncuk_core::sway::Hang;
use boncuk_core::sway::{
    BOX, CALM, Cord, EYE, Gust, LIVE, NOTICE, Swing, Wall, gaze, happy_eye, number_eye, only_eye, without_eye,
};
use objc2::MainThreadMarker;
use objc2::rc::Retained;
use objc2_app_kit::{NSAccessibilityButtonRole, NSColor, NSCursor, NSWindowOcclusionState};
use objc2_core_foundation::{CFRetained, CGPoint, CGRect, CGSize};
use objc2_core_graphics::{CGMutablePath, CGPath};
use objc2_quartz_core::{CALayer, CAShapeLayer, CATransform3D, kCALineCapRound};

use crate::view::{Desk, Input, Panel, TouchView, after, at_once, gently, rect, reduce_motion, set_image, svg};

/// The small button that puts the bead into the menu bar. The wide, almost clear ring
/// around it is there to be pressed: macOS lets clicks through where nothing is drawn.
const CLOSE: &str = r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="-4 -4 24 24" width="32" height="32"><circle cx="8" cy="8" r="11.800" fill="#0b1433" fill-opacity=".07"/><circle cx="8" cy="8" r="7.500" fill="#0b1433" fill-opacity=".86"/><circle cx="8" cy="8" r="7.200" fill="none" stroke="#fff" stroke-opacity=".35" stroke-width=".6"/><path d="M5.500 5.500l5 5M10.500 5.500l-5 5" stroke="#fff" stroke-width="1.500" stroke-linecap="round"/></svg>"##;
const CLOSE_SIZE: f64 = 32.0;
/// The small button shows itself when the pointer comes this near to the eye.
const NEAR: f64 = 130.0;
/// It is happy when the pointer comes this near.
const GUEST: f64 = 84.0;
/// The eye takes this long to grow, and becomes this much wider.
const GROW: f64 = 0.55;
const WIDER: f64 = 1.4;
/// What is left of it over an app that fills the display.
const FAINT: f64 = 0.38;
/// How far it may be pulled past the length of the cord.
const STRETCH: f64 = 110.0;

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
    /// The happy eye, which lies over the calm one.
    joy: Retained<CALayer>,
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
    /// How the hand changes the size of the eye: a little wider under the pointer.
    lean: Cell<f64>,
    /// The pointer is near enough to show the small button.
    near: Cell<bool>,
    happy: Cell<bool>,
    /// A number is in the eye.
    counting: Cell<bool>,
    /// The pointer went down on the small button.
    closing: Cell<bool>,
    /// The last place of the pointer and when, to know how fast it arrives.
    seen: Cell<(f64, f64, f64)>,
    live: Cell<bool>,
    follows: Cell<bool>,
    /// Changes when the breeze is turned on or off, so that old timers do nothing.
    weather: Cell<u32>,
    shown: Cell<bool>,
    /// Another app fills the display, so what is behind the bead must stay readable.
    faint: Cell<bool>,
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
            let me = me.clone();
            let view = TouchView::new(mtm, move |input| {
                if let Some(bead) = me.upgrade() {
                    bead.input(input);
                }
            });
            let panel = Panel::floating(mtm, &view, 2);
            panel.refuse_keys();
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
            let joy = CALayer::new();
            joy.setAnchorPoint(eye.anchorPoint());
            joy.setOpacity(0.0);
            glass.addSublayer(&joy);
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
                joy,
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
                lean: Cell::new(1.0),
                near: Cell::default(),
                happy: Cell::default(),
                counting: Cell::default(),
                closing: Cell::default(),
                seen: Cell::default(),
                live: Cell::default(),
                follows: Cell::new(true),
                weather: Cell::default(),
                shown: Cell::new(true),
                faint: Cell::default(),
                events,
            }
        });
        at_once(|| {
            set_image(&bead.glass, &svg(&without_eye()), desk.scale * 1.5);
            set_image(&bead.joy, &svg(&happy_eye()), desk.scale * 1.5);
            bead.size_eye();
        });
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
        self.counting.set(number.is_some());
        self.clear_up();
        self.cheer(false);
        match number {
            Some(number) => at_once(|| set_image(&self.eye, &svg(&number_eye(number)), self.desk.get().scale * 1.5)),
            None => self.show_eye(),
        }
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
            self.cheer(false);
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
        self.cheer(!pulled && far < GUEST * size.max(0.58) / 0.58);
        if over && self.pull.borrow().is_none() {
            // Again and again: the app in front sets its own cursor too.
            NSCursor::pointingHandCursor().set();
        }
        if over && !self.over.get() {
            self.over.set(true);
            self.clear_up();
            let speed = if now - then < 0.1 { (at.x - x) / (now - then).max(0.004) } else { 0.0 };
            self.greet(speed);
        } else if !over && self.pull.borrow().is_none() {
            self.leave();
        }
    }

    /// The pointer is a guest: the eye grows wide and bright, and the bead hops once. When
    /// it goes, the eye is calm again. Never while something is recorded or counted, when
    /// only the red eye may speak.
    fn cheer(&self, happy: bool) {
        let happy = happy && !self.live.get() && !self.counting.get();
        if self.happy.replace(happy) == happy {
            return;
        }
        gently(if happy { GROW } else { GROW * 0.8 }, || {
            self.size_eye();
            self.place_eye();
        });
        if happy && !reduce_motion() {
            self.swing.borrow_mut().vy -= 120.0;
            self.wake(false);
        }
    }

    fn show_eye(&self) {
        let drawing = only_eye(if self.live.get() { LIVE } else { CALM });
        at_once(|| set_image(&self.eye, &svg(&drawing), self.desk.get().scale * 1.5));
    }

    /// The calm and the happy eye lie on each other. Both grow and shrink together while one
    /// fades into the other, so the pupil widens and nothing jumps.
    fn size_eye(&self) {
        let happy = self.happy.get();
        // The happy one is already wide, and must stay inside the white.
        let lean = if happy { self.lean.get().min(1.05) } else { self.lean.get() };
        for (layer, size, seen) in
            [(&self.eye, if happy { WIDER } else { 1.0 }, !happy), (&self.joy, if happy { 1.0 } else { 1.0 / WIDER }, happy)]
        {
            layer.setTransform(CATransform3D::new_scale(size * lean, size * lean, 1.0));
            layer.setOpacity(if seen { 1.0 } else { 0.0 });
        }
    }

    fn lean(&self, seconds: f64, lean: f64) {
        self.lean.set(lean);
        gently(seconds, || self.size_eye());
    }

    /// The glass comes a little closer, the pupil widens, and it swings along with
    /// the pointer that brushed it.
    fn greet(&self, speed: f64) {
        crate::view::cursor_in_background();
        NSCursor::pointingHandCursor().set();
        crate::system::tap();
        self.lean(0.3, 1.13);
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
        self.clear_up();
        self.lean(0.3, 1.0);
        self.swing.borrow_mut().goal = self.home.get();
        if reduce_motion() { self.settle() } else { self.wake(false) }
    }

    fn gaze_at(&self, gaze: (f64, f64)) {
        if self.gaze.replace(gaze) != gaze {
            gently(if gaze == (0.0, 0.0) { 0.4 } else { 0.12 }, || self.place_eye());
        }
    }

    fn place_eye(&self) {
        let size = self.swing.borrow().now.size;
        // A wide iris has less room in the white.
        let room = if self.happy.get() { 0.4 } else { 1.0 };
        let gaze = (self.gaze.get().0 * room, self.gaze.get().1 * room);
        let place = CGPoint::new((EYE.0 - BOX.0 + gaze.0) * size, (EYE.1 - BOX.1 + gaze.1) * size);
        self.eye.setPosition(place);
        self.joy.setPosition(place);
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
        self.clear_up();
    }

    /// Steps back while another app fills the display. The pointer brings it back.
    pub fn set_faint(&self, faint: bool) {
        self.faint.set(faint);
        self.clear_up();
    }

    fn clear_up(&self) {
        let quiet = self.faint.get() && !self.over.get() && self.wall.get().is_none() && !self.counting.get();
        let strength = if quiet { FAINT } else { 1.0 };
        if self.panel.alphaValue() != strength {
            self.panel.fade(strength, 0.2);
        }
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
                self.lean(0.08, 0.94);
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
        self.lean(0.2, 1.13);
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
        let wall = self.wall.get().map(|r| Wall { x: r.origin.x, y: r.origin.y, width: r.size.width, height: r.size.height });
        let resting = {
            let mut swing = self.swing.borrow_mut();
            let seconds = seconds.clamp(0.001, 0.034);
            let steps = (seconds * 300.0).ceil();
            for _ in 0..steps as usize {
                hardest = hardest.max(swing.step(seconds / steps, room, wall));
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
            self.joy.setBounds(CGRect::new(CGPoint::new(0.0, 0.0), bounds));
            self.place_eye();
            let place = self.close_place();
            self.close.setPosition(CGPoint::new(place.x - corner.x, place.y - corner.y));
            let desk = self.desk.get();
            let home = self.home.get().x;
            let tied = desk.notch && (home - desk.frame.size.width / 2.0).abs() < 1.0;
            self.lip.setHidden(!tied);
            self.lip.setPath(Some(&lip(home - corner.x, 0.8 + size * 0.35)));
            let width = 1.0 + (size - 0.58) * 0.9;
            for ((layer, path), line) in
                self.cord.iter().zip(paths(&swing.cord((corner.x, corner.y), width))).zip([6.6, 2.5, 2.5])
            {
                layer.setPath(Some(&path));
                layer.setLineWidth(line * width);
            }
        });
    }
}

/// The core of the cord, and the strands from the lower to the upper one.
fn paths(cord: &Cord) -> [CFRetained<CGMutablePath>; 3] {
    let none = std::ptr::null();
    let [a, c, z] = cord.core;
    let core = CGMutablePath::new();
    unsafe {
        CGMutablePath::move_to_point(Some(&core), none, a.0, a.1);
        CGMutablePath::add_quad_curve_to_point(Some(&core), none, c.0, c.1, z.0, z.1);
    }
    let [right, left] = cord.strands.each_ref().map(|strand| {
        let path = CGMutablePath::new();
        for (from, to) in strand {
            unsafe {
                CGMutablePath::move_to_point(Some(&path), none, from.0, from.1);
                CGMutablePath::add_line_to_point(Some(&path), none, to.0, to.1);
            }
        }
        path
    });
    [core, right, left]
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

/// A number from 0 to 1 that is good enough for the weather.
fn chance() -> f64 {
    let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_micros());
    (now.wrapping_mul(0x9e37_79b9_7f4a_7c15) >> 20 & 0xffff) as f64 / 65535.0
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_eye_is_cut_out_of_both_drawings() {
        assert!(!without_eye().contains("class=\"ey\""));
        assert!(only_eye(LIVE).contains("#d1301f") && !only_eye(CALM).contains("#d1301f"));
        for number in 1..=5 {
            svg(&number_eye(number));
        }
        svg(CLOSE);
        svg(&happy_eye());
    }
}
