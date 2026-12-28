//! The bead on its cord, in a window of its own that is never larger than the bead. It
//! behaves as on the Mac: it moves when it is touched and when a breeze goes by, and in
//! between nothing runs.

use std::cell::{Cell, RefCell};
use std::path::PathBuf;
use std::rc::{Rc, Weak};
use std::time::Duration;

pub use boncuk_core::sway::Hang;
use boncuk_core::sway::{CALM, EYE, Gust, LIVE, NOTICE, Swing, Wall, gaze, number_eye, only_eye};

use crate::paint::{CLOSE_SIZE, Glass, Look};
use crate::view::{Desk, Hand, Input, Main, Point, Rect, Sheet, after, reduce_motion, set_hand};
use crate::win::now;

/// The small button shows itself when the pointer comes this near to the eye.
const NEAR: f64 = 130.0;
/// It is happy when the pointer comes this near.
const GUEST: f64 = 84.0;
const GROW: f64 = 0.55;
/// What is left of it over an app that fills the display.
const FAINT: f64 = 0.38;
/// How far it may be pulled past the length of the cord.
const STRETCH: f64 = 110.0;

pub struct Events {
    pub click: Box<dyn Fn()>,
    pub drop: Box<dyn Fn(PathBuf)>,
    /// The glass hit something, with this loudness.
    pub knock: Box<dyn Fn(f32)>,
    /// The small button was pressed: put it away.
    pub tuck: Box<dyn Fn()>,
    pub menu: Box<dyn Fn()>,
}

/// A value on its way to another one.
#[derive(Clone, Copy, Default)]
struct Glide {
    from: f64,
    to: f64,
    start: f64,
    length: f64,
}

impl Glide {
    fn at(value: f64) -> Self {
        Self { from: value, to: value, start: 0.0, length: 0.0 }
    }

    fn now(&self, time: f64) -> f64 {
        if self.length <= 0.0 || time >= self.start + self.length {
            return self.to;
        }
        let part = ((time - self.start) / self.length).clamp(0.0, 1.0);
        // Slow at both ends.
        self.from + (self.to - self.from) * part * part * (3.0 - 2.0 * part)
    }

    fn is_moving(&self, time: f64) -> bool {
        self.from != self.to && time < self.start + self.length
    }

    fn go(&mut self, to: f64, seconds: f64) {
        if self.to != to {
            let time = now();
            *self = Self { from: self.now(time), to, start: time, length: if reduce_motion() { 0.0 } else { seconds } };
        }
    }
}

#[derive(Default)]
struct Glides {
    gaze: (Glide, Glide),
    joy: Glide,
    lean: Glide,
    close: Glide,
    strength: Glide,
}

impl Glides {
    fn all(&self) -> [&Glide; 6] {
        [&self.gaze.0, &self.gaze.1, &self.joy, &self.lean, &self.close, &self.strength]
    }

    fn look(&self) -> Look {
        let time = now();
        Look {
            gaze: (self.gaze.0.now(time), self.gaze.1.now(time)),
            joy: self.joy.now(time),
            lean: self.lean.now(time),
            close: self.close.now(time),
        }
    }
}

struct Pull {
    grip: Point,
    start: Point,
    moved: bool,
    trail: Vec<(f64, f64, f64)>,
}

pub struct Bead {
    sheet: Sheet,
    glass: RefCell<Glass>,
    eye: RefCell<String>,
    glides: RefCell<Glides>,
    desk: Cell<Desk>,
    swing: RefCell<Swing>,
    pull: RefCell<Option<Pull>>,
    wall: Cell<Option<Wall>>,
    /// Where it hangs when nobody touches it. A pointer over it lifts it a little.
    home: Cell<Hang>,
    over: Cell<bool>,
    /// The pointer is near enough to show the small button.
    near: Cell<bool>,
    happy: Cell<bool>,
    counting: Cell<bool>,
    /// The pointer went down on the small button.
    closing: Cell<bool>,
    /// The last place of the pointer and when, to know how fast it arrives.
    seen: Cell<(f64, f64)>,
    live: Cell<bool>,
    follows: Cell<bool>,
    /// Changes when the breeze is turned on or off, so that old timers do nothing.
    weather: Cell<u32>,
    shown: Cell<bool>,
    /// Another app fills the display, so what is behind the bead must stay readable.
    faint: Cell<bool>,
    /// The bead swings, and not only its eye moves.
    swings: Cell<bool>,
    events: Events,
}

impl Bead {
    pub fn new(main: Main, desk: Desk, hang: Hang, events: Events) -> Rc<Self> {
        let bead = Rc::new_cyclic(|me: &Weak<Self>| {
            let me = me.clone();
            let sheet = Sheet::new(main, move |input| {
                if let Some(bead) = me.upgrade() {
                    bead.input(input);
                }
            });
            sheet.set_hand(Hand::Finger);
            sheet.accept_files();
            let eye = only_eye(CALM);
            Self {
                sheet,
                glass: RefCell::new(Glass::new(&eye, hang.size, desk.scale)),
                eye: RefCell::new(eye),
                glides: RefCell::new(Glides { lean: Glide::at(1.0), strength: Glide::at(1.0), ..Glides::default() }),
                desk: Cell::new(desk),
                swing: RefCell::new(Swing::new(hang)),
                pull: RefCell::default(),
                wall: Cell::default(),
                home: Cell::new(hang),
                over: Cell::default(),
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
                swings: Cell::default(),
                events,
            }
        });
        bead.settle();
        bead.sheet.show();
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
        let eye = match number {
            Some(number) => number_eye(number),
            None => only_eye(if self.live.get() { LIVE } else { CALM }),
        };
        self.glass.borrow_mut().set_eye(&eye);
        *self.eye.borrow_mut() = eye;
        if number.is_some() && !reduce_motion() && self.shown.get() {
            // Every number gives the cord a little tug.
            self.swing.borrow_mut().vy += 90.0;
            self.wake();
        }
        self.draw();
    }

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
            if bead.weather.get() == weather {
                bead.breeze();
                bead.wait_for_breeze(weather);
            }
        });
    }

    fn breeze(&self) {
        if !self.shown.get() || reduce_motion() || self.pull.borrow().is_some() {
            return;
        }
        let side = if chance() < 0.5 { -1.0 } else { 1.0 };
        self.swing.borrow_mut().gust = Gust { force: side * (110.0 + 150.0 * chance()), length: 1.6 + chance(), age: 0.0 };
        self.wake();
    }

    /// Takes the bead off the screen, or hangs it up again.
    pub fn set_shown(&self, shown: bool) {
        if self.shown.replace(shown) == shown {
            return;
        }
        if shown {
            // It drops in from above the edge.
            {
                let mut swing = self.swing.borrow_mut();
                swing.rest();
                if !reduce_motion() {
                    (swing.y, swing.vx) = (-swing.now.size * 90.0, 60.0);
                }
            }
            self.wake();
            self.sheet.show();
        } else {
            self.cheer(false);
            self.leave();
            self.settle();
            self.sheet.animate(false);
            self.sheet.hide();
        }
    }

    /// The pointer is somewhere on the screen.
    pub fn look(&self, at: Point) {
        if !self.shown.get() {
            return;
        }
        let at = self.local(at);
        let now = now();
        let (then, x) = self.seen.replace((now, at.x));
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
            self.glide(|g| g.close.go(near as u8 as f64, 0.16));
        }
        let over = far < 47.0 * size || self.on_close(at);
        self.cheer(!pulled && far < GUEST * size.max(0.58) / 0.58);
        if over && !self.over.get() {
            self.over.set(true);
            self.clear_up();
            let speed = if now - then < 0.1 { (at.x - x) / (now - then).max(0.004) } else { 0.0 };
            self.greet(speed);
        } else if !over && !pulled {
            self.leave();
        }
    }

    /// The pointer is a guest: the eye grows wide and bright, and the bead hops once. Never
    /// while something is recorded or counted, when only the red eye may speak.
    fn cheer(&self, happy: bool) {
        let happy = happy && !self.live.get() && !self.counting.get();
        if self.happy.replace(happy) == happy {
            return;
        }
        self.glide(|g| g.joy.go(happy as u8 as f64, if happy { GROW } else { GROW * 0.8 }));
        if happy && !reduce_motion() {
            self.swing.borrow_mut().vy -= 120.0;
            self.wake();
        }
    }

    /// Changes how it looks, and draws until that has arrived.
    fn glide(&self, change: impl FnOnce(&mut Glides)) {
        change(&mut self.glides.borrow_mut());
        if self.shown.get() {
            if reduce_motion() { self.draw() } else { self.sheet.animate(true) }
        }
    }

    /// The glass comes a little closer, the pupil widens, and it swings along with the
    /// pointer that brushed it.
    fn greet(&self, speed: f64) {
        self.glide(|g| g.lean.go(1.13, 0.3));
        let home = self.home.get();
        {
            let mut swing = self.swing.borrow_mut();
            swing.goal = Hang { cord: home.cord + 2.0, size: home.size * 1.07, ..home };
            if !reduce_motion() {
                swing.vx += (speed * 0.16).clamp(-190.0, 190.0);
            }
        }
        self.wake();
    }

    fn leave(&self) {
        if self.over.replace(false) {
            self.clear_up();
            self.glide(|g| g.lean.go(1.0, 0.3));
            self.swing.borrow_mut().goal = self.home.get();
            self.wake();
        }
    }

    fn gaze_at(&self, gaze: (f64, f64)) {
        let same = {
            let glides = self.glides.borrow();
            (glides.gaze.0.to, glides.gaze.1.to) == gaze
        };
        if !same {
            let seconds = if gaze == (0.0, 0.0) { 0.4 } else { 0.12 };
            self.glide(|g| {
                g.gaze.0.go(gaze.0, seconds);
                g.gaze.1.go(gaze.1, seconds);
            });
        }
    }

    /// The middle of the small button: beside the hole of the glass.
    fn close_place(&self) -> Point {
        let home = self.home.get();
        Point::new(home.x + 36.0 * home.size + 8.0, home.cord + 13.0 * home.size)
    }

    fn on_close(&self, at: Point) -> bool {
        let place = self.close_place();
        self.near.get() && (at.x - place.x).hypot(at.y - place.y) < CLOSE_SIZE / 2.0
    }

    /// Screen readers know a window by its title.
    pub fn set_label(&self, label: &str) {
        let label = crate::win::wide(label);
        let title = windows::core::PCWSTR(label.as_ptr());
        let _ = unsafe { windows::Win32::UI::WindowsAndMessaging::SetWindowTextW(self.sheet.handle(), title) };
    }

    pub fn set_wall(&self, wall: Option<Rect>) {
        self.wall.set(wall.map(|r| Wall { x: r.origin.x, y: r.origin.y, width: r.size.width, height: r.size.height }));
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
        if self.glides.borrow().strength.to != strength {
            self.glide(|g| g.strength.go(strength, 0.2));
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
        self.glide(|g| g.close.go(0.0, 0.1));
        self.swing.borrow_mut().goal = hang;
        if moved { self.settle() } else { self.wake() }
    }

    pub fn is_shown(&self) -> bool {
        self.sheet.is_shown()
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
                let at = self.local(at);
                let grip = {
                    let swing = self.swing.borrow();
                    Point::new(at.x - swing.x, at.y - swing.y)
                };
                *self.pull.borrow_mut() = Some(Pull { grip, start: at, moved: false, trail: Vec::new() });
                self.glide(|g| g.lean.go(0.94, 0.08));
            }
            Input::Drag(_) if self.closing.get() => {}
            Input::Drag(at) => {
                self.drag(self.local(at));
                set_hand(Hand::Move);
            }
            Input::Up(_) => self.release(),
            Input::Menu => (self.events.menu)(),
            Input::Drop(path) => (self.events.drop)(path),
            Input::Frame(seconds) => self.frame(seconds),
            Input::Move(_) | Input::Leave | Input::Lost | Input::Key { .. } | Input::Told => {}
        }
    }

    /// From all displays to ours, counted from below what is at the top of it.
    fn local(&self, at: Point) -> Point {
        let desk = self.desk.get();
        Point::new(at.x - desk.frame.origin.x, at.y - desk.frame.origin.y - desk.bar)
    }

    fn drag(&self, at: Point) {
        {
            let mut pull = self.pull.borrow_mut();
            let Some(pull) = &mut *pull else { return };
            if !pull.moved && (at.x - pull.start.x).hypot(at.y - pull.start.y) <= 5.0 {
                return;
            }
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
            pull.trail.push((now(), swing.x, swing.y));
            if pull.trail.len() > 6 {
                pull.trail.remove(0);
            }
            pull.moved = true;
        }
        if self.near.replace(false) {
            self.glide(|g| g.close.go(0.0, 0.12));
        }
        self.wake();
    }

    fn release(&self) {
        let Some(pull) = self.pull.borrow_mut().take() else { return };
        self.glide(|g| g.lean.go(1.13, 0.2));
        if !pull.moved {
            return (self.events.click)();
        }
        {
            let mut swing = self.swing.borrow_mut();
            swing.held = false;
            if let (Some(a), Some(b)) = (pull.trail.first(), pull.trail.last()) {
                let time = b.0 - a.0;
                if time > 0.004 && now() - b.0 < 0.09 {
                    swing.vx = ((b.1 - a.1) / time).clamp(-1500.0, 1500.0);
                    swing.vy = ((b.2 - a.2) / time).clamp(-1500.0, 1500.0);
                }
            }
        }
        self.wake();
    }

    fn wake(&self) {
        // A bead that is held follows the hand even when motion is reduced.
        if (reduce_motion() && self.pull.borrow().is_none()) || !self.shown.get() {
            return self.settle();
        }
        self.swings.set(true);
        self.sheet.animate(true);
    }

    fn frame(&self, seconds: f64) {
        if self.swings.get() {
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
            if resting && self.pull.borrow().is_none() {
                self.swing.borrow_mut().rest();
                self.swings.set(false);
            }
        }
        self.draw();
        let time = now();
        let moving = self.glides.borrow().all().iter().any(|g| g.is_moving(time));
        if !moving && !self.swings.get() {
            self.sheet.animate(false);
        }
    }

    fn settle(&self) {
        self.swing.borrow_mut().rest();
        self.swings.set(false);
        self.draw();
    }

    fn draw(&self) {
        let desk = self.desk.get();
        // The drawings are made for the size at rest, not for every size on the way.
        let size = self.home.get().size;
        if !self.glass.borrow().fits(size, desk.scale) {
            *self.glass.borrow_mut() = Glass::new(&self.eye.borrow(), size, desk.scale);
        }
        let place = self.close_place();
        let mut canvas =
            self.glass.borrow().draw(&self.swing.borrow(), self.glides.borrow().look(), (place.x, place.y));
        canvas.corner.1 += desk.bar;
        self.sheet.set_strength(self.glides.borrow().strength.now(now()));
        self.sheet.draw(&desk, &canvas);
    }
}

/// A number from 0 to 1 that is good enough for the weather.
fn chance() -> f64 {
    let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_micros());
    (now.wrapping_mul(0x9e37_79b9_7f4a_7c15) >> 20 & 0xffff) as f64 / 65535.0
}
