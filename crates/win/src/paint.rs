//! Draws the bead, the frames and the tools into pictures. Windows only shows them.
//!
//! Everything is given in points and drawn at the scale of the display.

use boncuk_core::sway::{BOX, CALM, Cord, EYE, Swing, happy_eye, without_eye};
use resvg::tiny_skia::*;
use resvg::usvg;

pub use resvg::tiny_skia::Pixmap;

/// The small button that puts the bead away.
const CLOSE: &str = r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="-4 -4 24 24" width="32" height="32"><circle cx="8" cy="8" r="11.800" fill="#0b1433" fill-opacity=".07"/><circle cx="8" cy="8" r="7.500" fill="#0b1433" fill-opacity=".86"/><circle cx="8" cy="8" r="7.200" fill="none" stroke="#fff" stroke-opacity=".35" stroke-width=".6"/><path d="M5.500 5.500l5 5M10.500 5.500l-5 5" stroke="#fff" stroke-width="1.500" stroke-linecap="round"/></svg>"##;
pub const CLOSE_SIZE: f64 = 32.0;
const SHADOW: &str = r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="-20 -20 132 146"><filter id="s" x="-30%" y="-30%" width="160%" height="160%"><feGaussianBlur stdDeviation="6"/></filter><ellipse cx="46" cy="60" rx="43" ry="43.500" fill="#000" fill-opacity=".32" filter="url(#s)"/></svg>"##;
/// The drawings are kept a little larger than they are shown, for when the bead grows.
const FINE: f64 = 1.25;

pub fn color(hex: u32, alpha: f64) -> Color {
    let part = |shift: u32| ((hex >> shift) & 0xff) as u8;
    Color::from_rgba8(part(16), part(8), part(0), (alpha.clamp(0.0, 1.0) * 255.0).round() as u8)
}

/// Our own SVG text as a picture of this size.
pub fn svg(text: &str, width: u32, height: u32) -> Pixmap {
    let mut out = Pixmap::new(width.max(1), height.max(1)).expect("a size above zero");
    let tree = usvg::Tree::from_str(text, &usvg::Options::default()).expect("our own SVG is valid");
    let size = tree.size();
    let scale = Transform::from_scale(out.width() as f32 / size.width(), out.height() as f32 / size.height());
    resvg::render(&tree, scale, &mut out.as_mut());
    out
}

/// A picture that is being drawn, with its place on the display in points.
pub struct Canvas {
    pub pixels: Pixmap,
    pub scale: f64,
    /// What is at the top left corner.
    pub corner: (f64, f64),
}

impl Canvas {
    /// At least as large as asked for, and on whole pixels.
    pub fn new(x: f64, y: f64, width: f64, height: f64, scale: f64) -> Self {
        let (left, top) = ((x * scale).floor(), (y * scale).floor());
        let (right, bottom) = (((x + width) * scale).ceil(), ((y + height) * scale).ceil());
        let pixels = Pixmap::new((right - left).max(1.0) as u32, (bottom - top).max(1.0) as u32).expect("a size above zero");
        Self { pixels, scale, corner: (left / scale, top / scale) }
    }

    fn place(&self) -> Transform {
        Transform::from_translate(-self.corner.0 as f32, -self.corner.1 as f32).post_scale(self.scale as f32, self.scale as f32)
    }

    pub fn fill(&mut self, path: &Path, tint: Color) {
        let place = self.place();
        self.pixels.fill_path(path, &paint(tint), FillRule::EvenOdd, place, None);
    }

    pub fn stroke(&mut self, path: &Path, tint: Color, width: f64) {
        let place = self.place();
        let stroke = Stroke { width: width as f32, line_cap: LineCap::Round, line_join: LineJoin::Round, ..Stroke::default() };
        self.pixels.stroke_path(path, &paint(tint), &stroke, place, None);
    }

    pub fn line(&mut self, from: (f64, f64), to: (f64, f64), tint: Color, width: f64) {
        let mut path = PathBuilder::new();
        path.move_to(from.0 as f32, from.1 as f32);
        path.line_to(to.0 as f32, to.1 as f32);
        if let Some(path) = path.finish() {
            self.stroke(&path, tint, width);
        }
    }

    /// Puts a picture into a box, turned around its own top left corner.
    fn put(&mut self, picture: &Pixmap, [x, y, width, height]: [f64; 4], turn: Transform, opacity: f64) {
        if opacity <= 0.004 {
            return;
        }
        let place = Transform::from_scale(width as f32 / picture.width() as f32, height as f32 / picture.height() as f32)
            .post_translate(x as f32, y as f32)
            .post_concat(turn)
            .post_concat(self.place());
        let how = PixmapPaint { opacity: opacity.min(1.0) as f32, quality: FilterQuality::Bilinear, ..PixmapPaint::default() };
        self.pixels.draw_pixmap(0, 0, picture.as_ref(), &how, place, None);
    }

    pub fn picture(&mut self, picture: &Pixmap, x: f64, y: f64, width: f64, height: f64) {
        self.put(picture, [x, y, width, height], Transform::identity(), 1.0);
    }

    /// Pixel for pixel, for words that must stay sharp.
    pub fn stamp(&mut self, picture: &Pixmap, x: f64, y: f64) {
        let at = |v: f64, corner: f64| ((v - corner) * self.scale).round() as i32;
        let (x, y) = (at(x, self.corner.0), at(y, self.corner.1));
        self.pixels.draw_pixmap(x, y, picture.as_ref(), &PixmapPaint::default(), Transform::identity(), None);
    }
}

fn paint(tint: Color) -> Paint<'static> {
    let mut paint = Paint { anti_alias: true, ..Paint::default() };
    paint.set_color(tint);
    paint
}

/// A box with round corners.
pub fn round(x: f64, y: f64, width: f64, height: f64, radius: f64) -> Path {
    let (x, y, w, h) = (x as f32, y as f32, width.max(0.1) as f32, height.max(0.1) as f32);
    let r = (radius as f32).min(w / 2.0).min(h / 2.0).max(0.0);
    // This much of the radius makes a quarter of a circle out of a curve.
    let k = r * 0.447_715;
    let mut p = PathBuilder::new();
    p.move_to(x + r, y);
    p.line_to(x + w - r, y);
    p.cubic_to(x + w - k, y, x + w, y + k, x + w, y + r);
    p.line_to(x + w, y + h - r);
    p.cubic_to(x + w, y + h - k, x + w - k, y + h, x + w - r, y + h);
    p.line_to(x + r, y + h);
    p.cubic_to(x + k, y + h, x, y + h - k, x, y + h - r);
    p.line_to(x, y + r);
    p.cubic_to(x, y + k, x + k, y, x + r, y);
    p.close();
    p.finish().expect("a box is a path")
}

/// The parts of the bead, drawn once for a scale and a size.
pub struct Glass {
    key: (f64, f64),
    glass: Pixmap,
    shadow: Pixmap,
    pub eye: Pixmap,
    joy: Pixmap,
    close: Pixmap,
}

/// How the bead looks at this moment. All of it moves by itself.
#[derive(Clone, Copy, Debug, Default)]
pub struct Look {
    pub gaze: (f64, f64),
    /// From 0, calm, to 1, happy.
    pub joy: f64,
    pub lean: f64,
    pub close: f64,
}

/// The happy pupil is this much wider.
const WIDER: f64 = 1.4;

impl Glass {
    pub fn new(eye: &str, size: f64, scale: f64) -> Self {
        let draw = |text: &str| drawing(text, size, scale);
        Self {
            key: (size, scale),
            glass: draw(&without_eye()),
            shadow: svg(SHADOW, (132.0 * size * scale) as u32, (146.0 * size * scale) as u32),
            eye: draw(eye),
            joy: draw(&happy_eye()),
            close: svg(CLOSE, (CLOSE_SIZE * scale) as u32, (CLOSE_SIZE * scale) as u32),
        }
    }

    pub fn fits(&self, size: f64, scale: f64) -> bool {
        self.key == (size, scale)
    }

    pub fn set_eye(&mut self, eye: &str) {
        self.eye = drawing(eye, self.key.0, self.key.1);
    }

    /// The whole bead with its cord, in a picture that is just large enough. `close` is the
    /// middle of the small button.
    pub fn draw(&self, swing: &Swing, look: Look, close: (f64, f64)) -> Canvas {
        let size = swing.now.size;
        // However it is turned, the glass stays within its height around the hole.
        let reach = (BOX.1 + BOX.3) * size + 14.0;
        let half = CLOSE_SIZE / 2.0;
        let left = (swing.x - reach).min(swing.now.x - 8.0).min(close.0 - half);
        let right = (swing.x + reach).max(swing.now.x + 8.0).max(close.0 + half);
        let bottom = (swing.y + reach).max(close.1 + half);
        let mut canvas = Canvas::new(left, 0.0, right - left, bottom, self.key.1);

        let width = 1.0 + (size - 0.58) * 0.9;
        draw_cord(&mut canvas, &swing.cord((0.0, 0.0), width), width);

        let (box_w, box_h) = (BOX.2 * size, BOX.3 * size);
        let hole = ((50.0 - BOX.0) * size, -BOX.1 * size);
        let turn = Transform::from_rotate_at(swing.turn.to_degrees() as f32, swing.x as f32, swing.y as f32);
        let (x, y) = (swing.x - hole.0, swing.y - hole.1);
        canvas.put(&self.shadow, [x - 20.0 * size, y - 20.0 * size + 3.0, 132.0 * size, 146.0 * size], turn, 1.0);
        canvas.put(&self.glass, [x, y, box_w, box_h], turn, 1.0);

        // A wide iris has less room in the white.
        let room = 1.0 - 0.6 * look.joy;
        let middle = ((EYE.0 - BOX.0) * size, (EYE.1 - BOX.1) * size);
        let gaze = (look.gaze.0 * room * size, look.gaze.1 * room * size);
        // The happy one is already wide, and must stay inside the white.
        let lean = look.lean + (look.lean.min(1.05) - look.lean) * look.joy;
        let calm = (1.0 + (WIDER - 1.0) * look.joy) * lean;
        let happy = (1.0 / WIDER + (1.0 - 1.0 / WIDER) * look.joy) * lean;
        for (picture, k, seen) in [(&self.eye, calm, 1.0 - look.joy), (&self.joy, happy, look.joy)] {
            let (px, py) = (x + gaze.0 + middle.0 * (1.0 - k), y + gaze.1 + middle.1 * (1.0 - k));
            canvas.put(picture, [px, py, box_w * k, box_h * k], turn, seen);
        }
        canvas.put(&self.close, [close.0 - half, close.1 - half, CLOSE_SIZE, CLOSE_SIZE], Transform::identity(), look.close);
        canvas
    }
}

fn drawing(text: &str, size: f64, scale: f64) -> Pixmap {
    let k = size * scale * FINE;
    svg(text, (BOX.2 * k).round() as u32, (BOX.3 * k).round() as u32)
}

fn draw_cord(canvas: &mut Canvas, cord: &Cord, width: f64) {
    let [a, c, z] = cord.core.map(|p| (p.0 as f32, p.1 as f32));
    let mut core = PathBuilder::new();
    core.move_to(a.0, a.1);
    core.quad_to(c.0, c.1, z.0, z.1);
    if let Some(core) = core.finish() {
        canvas.stroke(&core, color(0x8e1c13, 1.0), 6.6 * width);
    }
    for (strand, tint) in cord.strands.iter().zip([0xc22f22, 0xe2543f]) {
        let mut path = PathBuilder::new();
        for (from, to) in strand {
            path.move_to(from.0 as f32, from.1 as f32);
            path.line_to(to.0 as f32, to.1 as f32);
        }
        if let Some(path) = path.finish() {
            canvas.stroke(&path, color(tint, 1.0), 2.5 * width);
        }
    }
}

/// The bead as an icon beside the clock.
pub fn icon(live: bool, side: u32) -> Pixmap {
    let drawing = if live { boncuk_core::sway::LIVE } else { CALM };
    let mut out = Pixmap::new(side, side).expect("a size above zero");
    let width = (side as f64 * BOX.2 / BOX.3).round() as u32;
    let bead = svg(drawing, width, side);
    out.draw_pixmap(((side - width) / 2) as i32, 0, bead.as_ref(), &PixmapPaint::default(), Transform::identity(), None);
    out
}

/// A line drawing of the tools, in one colour.
pub fn symbol(paths: &str, ink: &str, side: u32) -> Pixmap {
    let text = format!(
        "<svg xmlns=\"http://www.w3.org/2000/svg\" viewBox=\"0 0 24 24\" fill=\"none\" stroke=\"{ink}\" \
         stroke-width=\"1.6\" stroke-linecap=\"round\" stroke-linejoin=\"round\">{}</svg>",
        paths.replace("currentColor", ink)
    );
    svg(&text, side, side)
}

/// Cuts a picture to a box with round corners. It fills the box, and what sticks out is
/// left away. A white edge goes around it.
pub fn framed(picture: &Pixmap, width: u32, height: u32, radius: f64, scale: f64) -> Pixmap {
    let mut out = Pixmap::new(width.max(1), height.max(1)).expect("a size above zero");
    let (w, h) = (out.width() as f64, out.height() as f64);
    let k = (w / picture.width() as f64).max(h / picture.height() as f64) as f32;
    let (x, y) = ((w as f32 - picture.width() as f32 * k) / 2.0, (h as f32 - picture.height() as f32 * k) / 2.0);
    let place = Transform::from_scale(k, k).post_translate(x, y);
    let shape = round(0.0, 0.0, w, h, radius * scale);
    let mut paint = Paint { anti_alias: true, ..Paint::default() };
    paint.shader = Pattern::new(picture.as_ref(), SpreadMode::Pad, FilterQuality::Bilinear, 1.0, place);
    out.fill_path(&shape, &paint, FillRule::Winding, Transform::identity(), None);
    let edge = 2.0 * scale;
    let ring = round(edge / 2.0, edge / 2.0, w - edge, h - edge, radius * scale - edge / 2.0);
    out.stroke_path(
        &ring,
        &self::paint(color(0xffffff, 1.0)),
        &Stroke { width: edge as f32, ..Stroke::default() },
        Transform::identity(),
        None,
    );
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use boncuk_core::settings::BeadSize;
    use boncuk_core::sway::{Hang, number_eye, only_eye};

    fn at(canvas: &Canvas, x: f64, y: f64) -> (u8, u8, u8, u8) {
        let place = |v: f64, corner: f64| ((v - corner) * canvas.scale) as u32;
        let p = canvas.pixels.pixel(place(x, canvas.corner.0), place(y, canvas.corner.1)).expect("inside");
        (p.red(), p.green(), p.blue(), p.alpha())
    }

    #[test]
    fn the_bead_is_blue_and_what_is_around_it_is_clear() {
        let hang = Hang::new(300.0, BeadSize::Normal);
        let swing = Swing::new(hang);
        let glass = Glass::new(&only_eye(CALM), hang.size, 2.0);
        let look = Look { lean: 1.0, ..Look::default() };
        let canvas = glass.draw(&swing, look, (340.0, 40.0));
        // The lower edge of the glass, the middle of the pupil, and the free corner.
        let (r, _, b, a) = at(&canvas, 300.0, swing.y + 82.0 * hang.size);
        assert!(b > 120 && r < 120 && a == 255, "{r} {b} {a}");
        let pupil = at(&canvas, 300.0 + 4.0 * hang.size, swing.y + EYE.1 * hang.size);
        assert!(pupil.0 < 40 && pupil.2 < 60 && pupil.3 == 255, "{pupil:?}");
        // Clicks go through where nothing is drawn.
        assert_eq!(at(&canvas, 262.0, 3.0).3, 0);
    }

    #[test]
    fn every_drawing_is_valid() {
        for number in 1..=5 {
            drawing(&number_eye(number), 1.0, 1.0);
        }
        assert!(icon(false, 32).pixels().iter().any(|p| p.alpha() == 255));
        assert_ne!(icon(false, 32).data(), icon(true, 32).data());
    }

    /// `BONCUK_PICTURES` names a folder for looking at them.
    #[test]
    fn the_looks_can_be_seen() {
        let Some(folder) = std::env::var_os("BONCUK_PICTURES").map(std::path::PathBuf::from) else { return };
        let hang = Hang::new(300.0, BeadSize::Large);
        let mut swing = Swing::new(hang);
        let calm = Look { lean: 1.0, ..Look::default() };
        let looks = [
            ("calm", calm),
            ("happy", Look { joy: 1.0, lean: 1.13, close: 1.0, gaze: (4.0, 2.0) }),
            ("half", Look { joy: 0.5, ..calm }),
        ];
        for (name, look) in looks {
            let glass = Glass::new(&only_eye(CALM), hang.size, 2.0);
            glass.draw(&swing, look, (339.0, 43.0)).pixels.save_png(folder.join(format!("{name}.png"))).unwrap();
        }
        (swing.x, swing.y, swing.turn) = (340.0, 90.0, -0.5);
        let glass = Glass::new(&number_eye(3), hang.size, 2.0);
        glass.draw(&swing, calm, (339.0, 43.0)).pixels.save_png(folder.join("pulled.png")).unwrap();
        icon(true, 64).save_png(folder.join("icon.png")).unwrap();
    }
}
