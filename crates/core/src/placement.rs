//! Where the camera and the picture may go: edges, thirds, magnet and corners.
//! Counted in points from the top left of the space below the menu bar.

use crate::settings::{Shape, Spot};

pub const MARGIN: f64 = 20.0;
const MAGNET: f64 = 11.0;
const SMALLEST: f64 = 88.0;
const SMALLEST_TALL: f64 = 72.0;
const LARGEST: f64 = 0.6;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Room {
    pub width: f64,
    pub height: f64,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Frame {
    pub x: f64,
    pub y: f64,
    pub width: f64,
    pub height: f64,
}

pub fn ratio(shape: Shape) -> f64 {
    match shape {
        Shape::Circle | Shape::Square => 1.0,
        Shape::Portrait => 0.75,
        Shape::Wide => 16.0 / 9.0,
    }
}

impl Room {
    /// The lines that attract, across and down: edges, thirds and the middle.
    pub fn lines(self) -> ([f64; 5], [f64; 5]) {
        let of = |v: f64| [MARGIN, v / 3.0, v / 2.0, v * 2.0 / 3.0, v - MARGIN];
        (of(self.width), of(self.height))
    }

    fn widths(self, ratio: f64) -> (f64, f64) {
        let least = if ratio < 1.0 { SMALLEST_TALL } else { SMALLEST };
        (least, (self.width * LARGEST).min(self.height * LARGEST * ratio).max(least))
    }
}

impl Frame {
    /// The nearest allowed frame with this ratio, around the same middle.
    pub fn fit(self, ratio: f64, room: Room) -> Self {
        let (least, most) = room.widths(ratio);
        let width = self.width.clamp(least, most);
        let height = width / ratio;
        let (cx, cy) = (self.x + self.width / 2.0, self.y + self.height / 2.0);
        Self { x: cx - width / 2.0, y: cy - height / 2.0, width, height }.inside(room)
    }

    pub fn inside(self, room: Room) -> Self {
        let x = self.x.clamp(0.0, (room.width - self.width).max(0.0));
        let y = self.y.clamp(0.0, (room.height - self.height).max(0.0));
        Self { x, y, ..self }
    }

    /// Another ratio with the same area, as when the camera changes its shape.
    pub fn reshape(self, ratio: f64, room: Room) -> Self {
        let width = (self.width * self.height * ratio).sqrt();
        let (cx, cy) = (self.x + self.width / 2.0, self.y + self.height / 2.0);
        let height = width / ratio;
        Self { x: cx - width / 2.0, y: cy - height / 2.0, width, height }.fit(ratio, room)
    }

    /// Moves to the lines that are close, and tells which ones hold it.
    pub fn snap(self, room: Room) -> (Self, Option<f64>, Option<f64>) {
        let (across, down) = room.lines();
        let hold = |place: f64, size: f64, lines: [f64; 5]| {
            let places = [lines[0], lines[1] - size / 2.0, lines[2] - size / 2.0, lines[3] - size / 2.0, lines[4] - size];
            places
                .into_iter()
                .zip(lines)
                .filter(|(p, _)| (place - p).abs() < MAGNET)
                .min_by(|a, b| (place - a.0).abs().total_cmp(&(place - b.0).abs()))
        };
        let (x, y) = (hold(self.x, self.width, across), hold(self.y, self.height, down));
        let frame = Self { x: x.map_or(self.x, |h| h.0), y: y.map_or(self.y, |h| h.0), ..self };
        (frame, x.map(|h| h.1), y.map(|h| h.1))
    }

    /// Drags a corner by (dx, dy). The ratio is kept and the opposite corner stays.
    /// Corners: 0 top left, 1 top right, 2 bottom left, 3 bottom right.
    pub fn resize(self, corner: usize, dx: f64, dy: f64, room: Room) -> Self {
        let ratio = self.width / self.height;
        let (right, bottom) = (corner % 2 == 1, corner > 1);
        let (sx, sy) = (if right { 1.0 } else { -1.0 }, if bottom { 1.0 } else { -1.0 });
        let fixed_x = if right { self.x } else { self.x + self.width };
        let fixed_y = if bottom { self.y } else { self.y + self.height };
        let wanted = if dx.abs() > (dy * ratio).abs() { self.width + dx * sx } else { self.width + dy * sy * ratio };
        let (least, most) = room.widths(ratio);
        let room_x = if right { room.width - fixed_x } else { fixed_x };
        let room_y = if bottom { room.height - fixed_y } else { fixed_y };
        let width = wanted.max(least).min(most).min(room_x).min(room_y * ratio);
        let height = width / ratio;
        Self {
            x: if right { fixed_x } else { fixed_x - width },
            y: if bottom { fixed_y } else { fixed_y - height },
            width,
            height,
        }
    }

    /// One of nine places, counted like a phone's keys from 0.
    pub fn at(self, place: usize, room: Room) -> Self {
        let of = |i: usize, size: f64, room: f64| [MARGIN, (room - size) / 2.0, room - size - MARGIN][i.min(2)];
        Self { x: of(place % 3, self.width, room.width), y: of(place / 3, self.height, room.height), ..self }
    }

    pub fn to_spot(self, room: Room) -> Spot {
        Spot {
            x: (self.x + self.width / 2.0) / room.width,
            y: (self.y + self.height / 2.0) / room.height,
            width: self.width / room.width,
        }
    }

    pub fn from_spot(spot: Spot, ratio: f64, room: Room) -> Self {
        let width = spot.width * room.width;
        let height = width / ratio;
        Self { x: spot.x * room.width - width / 2.0, y: spot.y * room.height - height / 2.0, width, height }.fit(ratio, room)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const ROOM: Room = Room { width: 1728.0, height: 1080.0 };
    const FRAME: Frame = Frame { x: 400.0, y: 300.0, width: 180.0, height: 120.0 };

    #[test]
    fn the_magnet_holds_only_what_is_close() {
        let near = Frame { x: 27.0, y: 475.0, ..FRAME };
        let (frame, x, y) = near.snap(ROOM);
        assert_eq!((frame.x, frame.y), (20.0, 480.0));
        assert_eq!((x, y), (Some(20.0), Some(540.0)));
        assert_eq!(Frame { x: 200.0, y: 200.0, ..FRAME }.snap(ROOM).1, None);
    }

    #[test]
    fn resizing_keeps_the_ratio_and_the_opposite_corner() {
        for corner in 0..4 {
            for (dx, dy) in [(60.0, 10.0), (-60.0, 5.0), (3.0, 90.0), (-4000.0, -4000.0), (4000.0, 4000.0)] {
                let f = FRAME.resize(corner, dx, dy, ROOM);
                assert!((f.width / f.height - 1.5).abs() < 1e-9);
                let fixed =
                    |f: Frame| (if corner % 2 == 1 { f.x } else { f.x + f.width }, if corner > 1 { f.y } else { f.y + f.height });
                let (a, b) = (fixed(f), fixed(FRAME));
                assert!((a.0 - b.0).abs() < 1e-9 && (a.1 - b.1).abs() < 1e-9, "corner {corner}");
                assert!(f.width >= SMALLEST && f.x >= -1e-9 && f.y >= -1e-9);
                assert!(f.x + f.width <= ROOM.width + 1e-9 && f.y + f.height <= ROOM.height + 1e-9);
            }
        }
    }

    #[test]
    fn a_new_shape_keeps_the_area() {
        let f = FRAME.reshape(ratio(Shape::Wide), ROOM);
        assert!((f.width * f.height - 180.0 * 120.0).abs() < 1.0);
    }

    #[test]
    fn a_saved_place_fits_another_display() {
        let spot = FRAME.at(8, ROOM).to_spot(ROOM);
        let same = Frame::from_spot(spot, 1.5, ROOM);
        assert!((same.x - (1728.0 - 200.0)).abs() < 1e-6 && (same.y - (1080.0 - 140.0)).abs() < 1e-6);
        let small = Room { width: 1000.0, height: 600.0 };
        let f = Frame::from_spot(spot, 1.5, small);
        assert!(f.x + f.width <= 1000.0 && f.y + f.height <= 600.0);
    }
}
