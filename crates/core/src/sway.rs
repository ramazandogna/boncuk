//! How the bead swings on its cord, and what its eye looks like. No drawing in here.

use crate::settings::BeadSize;

pub const CALM: &str = include_str!("../../../design/icon/boncuk.svg");
pub const LIVE: &str = include_str!("../../../design/icon/boncuk-recording.svg");
/// The box of the drawing: left, top, width, height. The cord holds it at (50, 0).
pub const BOX: (f64, f64, f64, f64) = (4.0, -8.0, 92.0, 106.0);
/// The middle of the eye in the drawing.
pub const EYE: (f64, f64) = (54.0, 57.0);
/// How far the iris can move before it leaves the white, in units of the drawing.
pub const GAZE: f64 = 6.4;
/// The eye notices the pointer within this many points.
pub const NOTICE: f64 = 280.0;
/// The eye of a happy bead: wide, with light in it.
const HAPPY: &str = r##"<circle cx="54.200" cy="57" r="21" fill="#58b8f0"/><circle cx="54.200" cy="57.500" r="14.500" fill="#070a14"/><circle cx="60" cy="51" r="5.200" fill="#fff"/><circle cx="48.500" cy="63.500" r="2.600" fill="#fff" fill-opacity=".9"/><circle cx="59.500" cy="65" r="1.300" fill="#fff" fill-opacity=".75"/>"##;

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

pub fn happy_eye() -> String {
    format!("{}{HAPPY}</svg>", &CALM[..CALM.find('>').map_or(0, |i| i + 1)])
}

/// The drawing without its iris and pupil, which move on their own.
pub fn without_eye() -> String {
    let (start, end) = eye_part(CALM);
    format!("{}{}", &CALM[..start], &CALM[end..])
}

pub fn only_eye(drawing: &str) -> String {
    let (start, end) = eye_part(drawing);
    let header = drawing.find('>').map_or(0, |i| i + 1);
    format!("{}{}</svg>", &drawing[..header], &drawing[start..end])
}

fn eye_part(drawing: &str) -> (usize, usize) {
    let start = drawing.find("<g class=\"ey\">").expect("the drawing has an eye");
    (start, start + drawing[start..].find("</g>").expect("the group ends") + 4)
}

/// A red iris with a number, in lines so that no font is needed.
pub fn number_eye(number: u32) -> String {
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
pub fn gaze(dx: f64, dy: f64, turn: f64) -> (f64, f64) {
    let far = dx.hypot(dy);
    if far < 1.0 {
        return (0.0, 0.0);
    }
    let reach = GAZE * (far / 70.0).min(1.0);
    let (x, y) = (dx / far * reach, dy / far * reach);
    // The glass may be turned; the eye still looks at the same place.
    (x * turn.cos() + y * turn.sin(), y * turn.cos() - x * turn.sin())
}

/// A push of air that rises and falls.
#[derive(Clone, Copy, Default)]
pub struct Gust {
    pub force: f64,
    pub length: f64,
    pub age: f64,
}

impl Gust {
    pub fn is_over(&self) -> bool {
        self.age >= self.length
    }

    pub fn blow(&mut self, h: f64) -> f64 {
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
pub struct Swing {
    pub now: Hang,
    pub goal: Hang,
    pub x: f64,
    pub y: f64,
    pub vx: f64,
    pub vy: f64,
    pub turn: f64,
    pub spin: f64,
    pub held: bool,
    pub gust: Gust,
}

impl Swing {
    const PULL: f64 = 2500.0;
    const SPRING: f64 = 900.0;

    pub fn new(hang: Hang) -> Self {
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

    pub fn rest(&mut self) {
        self.now = self.goal;
        (self.x, self.y) = (self.now.x, self.now.cord + Self::PULL / Self::SPRING);
        (self.vx, self.vy, self.turn, self.spin) = (0.0, 0.0, 0.0, 0.0);
    }

    pub fn is_resting(&self) -> bool {
        let moving = self.vx.abs() + self.vy.abs() + self.spin.abs() * 30.0;
        let going = (self.goal.x - self.now.x).abs() + (self.goal.cord - self.now.cord).abs();
        !self.held && self.gust.is_over() && moving + going + (self.goal.size - self.now.size).abs() * 90.0 < 1.6
    }

    /// Where a point of the drawing is that lies straight below the hole.
    pub fn middle(&self, below: f64) -> (f64, f64) {
        let below = below * self.now.size;
        (self.x - self.turn.sin() * below, self.y + self.turn.cos() * below)
    }

    /// Moves on by `h` seconds. Returns the speed of the hardest hit.
    pub fn step(&mut self, h: f64, room: (f64, f64), wall: Option<Wall>) -> f64 {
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
            let near_x = x.clamp(wall.x, wall.x + wall.width);
            let near_y = y.clamp(wall.y, wall.y + wall.height);
            let gap = (x - near_x).hypot(y - near_y);
            if gap < radius && gap > 0.01 {
                push(self, (x - near_x) / gap, (y - near_y) / gap, radius - gap);
            }
        }
        hardest
    }

    /// The cord and the two strands braided over it, counted from `corner`.
    pub fn cord(&self, corner: (f64, f64), w: f64) -> Cord {
        let a = (self.now.x - corner.0, -4.0 - corner.1);
        let z = (self.x - corner.0, self.y - corner.1);
        let length = (z.0 - a.0).hypot(self.y);
        let slack = (self.now.cord - length).max(0.0);
        let c = ((a.0 + z.0) / 2.0 + slack * 0.75, (a.1 + z.1) / 2.0 + slack * 0.25);
        let at = |t: f64| {
            let (p, q, r) = ((1.0 - t) * (1.0 - t), 2.0 * t * (1.0 - t), t * t);
            (p * a.0 + q * c.0 + r * z.0, p * a.1 + q * c.1 + r * z.1)
        };
        let mut strands = [Vec::new(), Vec::new()];
        let knots = ((length + slack) / (3.7 * w)).round().max(4.0) as usize;
        for i in 0..=knots {
            let t = i as f64 / knots as f64;
            let (p, next, before) = (at(t), at((t + 0.02).min(1.0)), at((t - 0.02).max(0.0)));
            let l = (next.0 - before.0).hypot(next.1 - before.1).max(1e-6);
            let (tx, ty) = ((next.0 - before.0) / l, (next.1 - before.1) / l);
            let mark = |across: f64, along: f64| (p.0 - ty * across * w + tx * along * w, p.1 + tx * across * w + ty * along * w);
            strands[0].push((mark(-2.6, -0.6), mark(0.3, 3.2)));
            strands[1].push((mark(2.6, -2.4), mark(-0.3, 1.4)));
        }
        Cord { core: [a, c, z], strands }
    }
}

type Point = (f64, f64);

/// The core is one bent line: its start, what pulls it, and its end. The strands are
/// short straight ones.
pub struct Cord {
    pub core: [Point; 3],
    pub strands: [Vec<(Point, Point)>; 2],
}

/// The panel, which the bead bounces off.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Wall {
    pub x: f64,
    pub y: f64,
    pub width: f64,
    pub height: f64,
}

#[cfg(test)]
mod tests {
    use super::*;

    const REST: Hang = Hang { x: 500.0, cord: Hang::CORD, size: 0.58 };
    const ROOM: (f64, f64) = (1000.0, 700.0);

    fn run(swing: &mut Swing, wall: Option<Wall>) -> (f64, f64) {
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
    fn hits_the_panel_and_does_not_enter_it() {
        let wall = Wall { x: 328.0, y: 96.0, width: 344.0, height: 380.0 };
        let mut swing = Swing::new(REST);
        (swing.y, swing.vy) = (20.0, 1400.0);
        let (_, hardest) = run(&mut swing, Some(wall));
        assert!(hardest > 240.0);
        assert!(swing.y + (52.0 + 43.5) * swing.now.size <= 97.0);
    }
}
