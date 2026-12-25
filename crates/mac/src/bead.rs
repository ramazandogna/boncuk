//! The bead on its cord. It moves only when it is pulled; at rest nothing runs.

use std::cell::{Cell, RefCell};
use std::path::PathBuf;
use std::rc::{Rc, Weak};

use objc2::MainThreadMarker;
use objc2::rc::Retained;
use objc2_app_kit::{NSAccessibilityButtonRole, NSColor, NSCursor};
use objc2_core_foundation::{CFRetained, CGPoint, CGRect, CGSize};
use objc2_core_graphics::CGMutablePath;
use objc2_quartz_core::{CALayer, CAShapeLayer, CATransform3D, kCALineCapRound};

use crate::view::{Desk, Input, Panel, TouchView, at_once, reduce_motion, set_image, svg};

const CALM: &str = include_str!("../../../design/icon/boncuk.svg");
const LIVE: &str = include_str!("../../../design/icon/boncuk-recording.svg");
/// The box of the drawing: left, top, width, height. The cord holds it at (50, 0).
const BOX: (f64, f64, f64, f64) = (4.0, -8.0, 92.0, 106.0);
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
    pub const SMALL: f64 = 0.58;
    pub const CORD: f64 = 24.0;
}

pub struct Events {
    pub click: Box<dyn Fn()>,
    pub drop: Box<dyn Fn(PathBuf)>,
    /// The glass hit something, with this loudness.
    pub knock: Box<dyn Fn(f32)>,
}

pub struct Bead {
    panel: Retained<Panel>,
    view: Retained<TouchView>,
    glass: Retained<CALayer>,
    cord: [Retained<CAShapeLayer>; 3],
    desk: Cell<Desk>,
    swing: RefCell<Swing>,
    pull: RefCell<Option<Pull>>,
    /// The panel, which the bead bounces off. Relative to the display.
    wall: Cell<Option<CGRect>>,
    /// Top left of the window, relative to the display.
    corner: Cell<CGPoint>,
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
            // The cord comes from behind the notch, so nothing shows above it.
            view.base().setMasksToBounds(true);
            let glass = CALayer::new();
            glass.setAnchorPoint(CGPoint::new((50.0 - BOX.0) / BOX.2, -BOX.1 / BOX.3));
            view.base().addSublayer(&glass);
            view.accept_files();
            view.set_cursor(NSCursor::pointingHandCursor());
            Self {
                panel,
                view,
                glass,
                cord,
                desk: Cell::new(desk),
                swing: RefCell::new(Swing::new(hang)),
                pull: RefCell::default(),
                wall: Cell::default(),
                corner: Cell::new(CGPoint::new(0.0, 0.0)),
                events,
            }
        });
        bead.set_live(false);
        bead.settle();
        bead.panel.orderFrontRegardless();
        bead
    }

    /// The pupil turns red while recording.
    pub fn set_live(&self, live: bool) {
        at_once(|| set_image(&self.glass, &svg(if live { LIVE } else { CALM }), self.desk.get().scale * 1.5));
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
        self.swing.borrow_mut().goal = hang;
        if moved || reduce_motion() { self.settle() } else { self.wake() }
    }

    pub fn is_shown(&self) -> bool {
        self.panel.isVisible()
    }

    fn input(&self, input: Input) {
        match input {
            Input::Down(at) => {
                let swing = self.swing.borrow();
                let at = self.local(at);
                let grip = CGPoint::new(at.x - swing.x, at.y - swing.y);
                *self.pull.borrow_mut() = Some(Pull { grip, start: at, moved: false, trail: Vec::new() });
            }
            Input::Drag(at) => self.drag(self.local(at)),
            Input::Up(_) => self.release(),
            Input::Press => (self.events.click)(),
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
        pull.moved = true;
        self.wake();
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
        if reduce_motion() { self.settle() } else { self.wake() }
    }

    fn wake(&self) {
        let desk = self.desk.get();
        self.window(CGRect::new(CGPoint::new(0.0, 0.0), CGSize::new(desk.frame.size.width, 620.0)));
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
            let width = BOX.2 * size + 8.0;
            CGRect::new(
                CGPoint::new((swing.x - width / 2.0).round(), 0.0),
                CGSize::new(width, swing.y + (BOX.1 + BOX.3) * size + 4.0),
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
            let width = 1.0 + (size - Hang::SMALL) * 0.9;
            for ((layer, path), line) in self.cord.iter().zip(swing.cord(corner, width)).zip([6.6, 2.5, 2.5]) {
                layer.setPath(Some(&path));
                layer.setLineWidth(line * width);
            }
        });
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
}

impl Swing {
    const PULL: f64 = 2500.0;
    const SPRING: f64 = 900.0;

    fn new(hang: Hang) -> Self {
        let mut swing = Self { now: hang, goal: hang, x: 0.0, y: 0.0, vx: 0.0, vy: 0.0, turn: 0.0, spin: 0.0, held: false };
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
        !self.held && moving + going + (self.goal.size - self.now.size).abs() * 90.0 < 1.6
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
            let (mut fx, mut fy) = (0.0, Self::PULL);
            if length > self.now.cord {
                let force = Self::SPRING * (length - self.now.cord) + 16.0 * (self.vx * nx + self.vy * ny);
                fx -= nx * force;
                fy -= ny * force;
            }
            let drag = (-3.0 * h).exp();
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

        let (radius, below) = (43.5 * self.now.size, 52.0 * self.now.size);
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
        let center = |s: &Self| (s.x - s.turn.sin() * below, s.y + s.turn.cos() * below);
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

    const REST: Hang = Hang { x: 500.0, cord: Hang::CORD, size: Hang::SMALL };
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
    fn hits_the_panel_and_does_not_enter_it() {
        let wall = crate::view::rect(328.0, 96.0, 344.0, 380.0);
        let mut swing = Swing::new(REST);
        (swing.y, swing.vy) = (20.0, 1400.0);
        let (_, hardest) = run(&mut swing, Some(wall));
        assert!(hardest > 240.0);
        assert!(swing.y + (52.0 + 43.5) * swing.now.size <= 97.0);
    }
}
