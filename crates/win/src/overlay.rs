//! The camera and the picture on the screen, and the tools around them.
//!
//! The two windows are recorded. The grid, the corners and the tools are other
//! windows, which are left out of the recording.

use std::cell::{Cell, RefCell};
use std::path::{Path, PathBuf};
use std::rc::{Rc, Weak};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::Duration;

use boncuk_core::placement::{Frame, Room, ratio};
use boncuk_core::settings::{Shape, Spot};
use boncuk_core::words::Tongue;
use windows::Win32::System::Com::*;
use windows::Win32::System::Ole::OleInitialize;
use windows::Win32::UI::Input::KeyboardAndMouse::*;
use windows::Win32::UI::Shell::Common::COMDLG_FILTERSPEC;
use windows::Win32::UI::Shell::*;
use windows::core::PCWSTR;

use crate::camera::Camera;
use crate::paint::{Canvas, Pixmap, color, framed, round, symbol};
use crate::system::is_dark;
use crate::text::line;
use crate::view::{Desk, Hand, Input, Main, Point, Sheet, after};
use crate::win::{text, wide, wide_path};
use crate::{Result, picture};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Which {
    Camera,
    Picture,
}

pub struct Events {
    pub moved: Box<dyn Fn(Which, Spot)>,
    pub shape: Box<dyn Fn(Shape)>,
    pub grid: Box<dyn Fn(bool)>,
    pub choose_picture: Box<dyn Fn()>,
    /// The magnet took hold.
    pub snapped: Box<dyn Fn()>,
    /// A key that is not ours, such as Ctrl+R while the camera has the keys.
    pub key: Box<dyn Fn(String)>,
}

struct Item {
    sheet: Sheet,
    content: RefCell<Option<Pixmap>>,
    frame: Cell<Frame>,
    ratio: Cell<f64>,
    shown: Cell<bool>,
    spot: Cell<Option<Spot>>,
}

struct Hold {
    from: Point,
    start: Frame,
    corner: Option<usize>,
}

/// A button of the tools, in points of the display.
struct Button {
    place: Frame,
    tool: Tool,
    label: &'static str,
}

pub struct Overlays {
    me: Weak<Self>,
    desk: Cell<Desk>,
    camera: Item,
    picture: Item,
    eye: RefCell<Option<Camera>>,
    shape: Cell<Shape>,
    tongue: Cell<Tongue>,
    grid_on: Cell<bool>,
    editable: Cell<bool>,
    selected: Cell<Option<Which>>,
    places_open: Cell<bool>,
    hold: RefCell<Option<Hold>>,
    last_lines: Cell<(Option<f64>, Option<f64>)>,
    lines: Sheet,
    corners: Sheet,
    tools: Sheet,
    buttons: RefCell<Vec<Button>>,
    /// The button under the pointer, whose name is shown.
    over: Cell<Option<usize>>,
    events: Events,
}

impl Overlays {
    pub fn new(main: Main, desk: Desk, events: Events) -> Rc<Self> {
        Rc::new_cyclic(|me: &Weak<Self>| {
            let sheet = |work: fn(&Self, Input)| {
                let me = me.clone();
                Sheet::new(main, move |input| {
                    if let Some(me) = me.upgrade() {
                        work(&me, input);
                    }
                })
            };
            let item = |work: fn(&Self, Input), ratio: f64| {
                let sheet = sheet(work);
                sheet.set_hand(Hand::Move);
                Item {
                    sheet,
                    content: RefCell::default(),
                    frame: Cell::new(Frame { x: 0.0, y: 0.0, width: 1.0, height: 1.0 }),
                    ratio: Cell::new(ratio),
                    shown: Cell::new(false),
                    spot: Cell::default(),
                }
            };
            let lines = sheet(|_, _| {});
            lines.let_through();
            let tools = sheet(Self::touch_tools);
            tools.set_hand(Hand::Finger);
            Self {
                me: me.clone(),
                desk: Cell::new(desk),
                camera: item(|me, input| me.touch(Which::Camera, None, input), 1.0),
                picture: item(|me, input| me.touch(Which::Picture, None, input), 1.5),
                eye: RefCell::default(),
                shape: Cell::default(),
                tongue: Cell::new(Tongue::En),
                grid_on: Cell::new(true),
                editable: Cell::new(true),
                selected: Cell::default(),
                places_open: Cell::default(),
                hold: RefCell::default(),
                last_lines: Cell::default(),
                lines,
                corners: sheet(Self::touch_corner),
                tools,
                buttons: RefCell::default(),
                over: Cell::default(),
                events,
            }
        })
    }

    fn item(&self, which: Which) -> &Item {
        if which == Which::Camera { &self.camera } else { &self.picture }
    }

    fn room(&self) -> Room {
        let desk = self.desk.get();
        Room { width: desk.frame.size.width, height: desk.frame.size.height - desk.bar }
    }

    /// The windows that belong in a recording now.
    pub fn windows(&self) -> Vec<u32> {
        [&self.camera, &self.picture].iter().filter(|i| i.shown.get()).map(|i| i.sheet.id()).collect()
    }

    pub fn set_words(&self, tongue: Tongue) {
        self.tongue.set(tongue);
        for (item, name) in [(&self.camera, tongue.camera()), (&self.picture, tongue.picture())] {
            let name = wide(name);
            let title = PCWSTR(name.as_ptr());
            let _ = unsafe { windows::Win32::UI::WindowsAndMessaging::SetWindowTextW(item.sheet.handle(), title) };
        }
    }

    pub fn set_desk(&self, desk: Desk) {
        if self.desk.replace(desk) != desk {
            for which in [Which::Camera, Which::Picture] {
                self.restore(which);
            }
            self.arrange();
        }
    }

    pub fn set_grid(&self, on: bool) {
        if self.grid_on.replace(on) != on {
            self.arrange();
        }
    }

    /// Tools are for preparing. While recording the windows can only be moved.
    pub fn set_editable(&self, on: bool) {
        self.editable.set(on);
        if !on {
            self.deselect();
        }
    }

    pub fn set_spot(&self, which: Which, spot: Option<Spot>) {
        self.item(which).spot.set(spot);
        self.restore(which);
    }

    pub fn set_shape(&self, shape: Shape) {
        if self.shape.replace(shape) == shape && self.camera.frame.get().width > 1.0 {
            return;
        }
        self.camera.ratio.set(ratio(shape));
        let frame = self.camera.frame.get().reshape(ratio(shape), self.room());
        self.camera.frame.set(frame);
        self.arrange();
        self.save(Which::Camera);
    }

    pub fn set_picture(&self, path: &Path) -> Result<()> {
        let image = picture::load(path, Some(2048))?;
        let ratio = (image.width as f64 / image.height.max(1) as f64).clamp(0.2, 5.0);
        *self.picture.content.borrow_mut() = image.to_pixmap();
        self.picture.ratio.set(ratio);
        // Its size and place stay when it is replaced.
        self.picture.frame.set(self.picture.frame.get().reshape(ratio, self.room()));
        self.arrange();
        Ok(())
    }

    pub fn has_picture(&self) -> bool {
        self.picture.content.borrow().is_some()
    }

    /// Shows or hides one of them. A shown one is selected when it can be edited.
    pub fn show(&self, which: Which, on: bool) -> Result<()> {
        let item = self.item(which);
        if item.shown.get() == on {
            return Ok(());
        }
        if which == Which::Camera {
            let camera = if on { Some(Camera::open(self.camera.sheet.sender())?) } else { None };
            *self.eye.borrow_mut() = camera;
            *self.camera.content.borrow_mut() = None;
        }
        item.shown.set(on);
        if on {
            if item.frame.get().width <= 1.0 {
                self.restore(which);
            }
            self.arrange();
            item.sheet.show();
        } else {
            item.sheet.hide();
            if self.selected.get() == Some(which) {
                self.deselect();
            }
        }
        Ok(())
    }

    fn restore(&self, which: Which) {
        let item = self.item(which);
        let (ratio, room) = (item.ratio.get(), self.room());
        let frame = match item.spot.get() {
            Some(spot) => Frame::from_spot(spot, ratio, room),
            None => {
                // First time: camera at the bottom left, picture at the bottom right.
                let width = if which == Which::Camera { 200.0 } else { 260.0 };
                let frame = Frame { x: 0.0, y: 0.0, width, height: width / ratio }.fit(ratio, room);
                let frame = frame.at(if which == Which::Camera { 6 } else { 8 }, room);
                Frame { y: frame.y - 52.0, ..frame }
            }
        };
        item.frame.set(frame);
        self.arrange();
    }

    fn save(&self, which: Which) {
        let item = self.item(which);
        if item.frame.get().width > 1.0 {
            let spot = item.frame.get().to_spot(self.room());
            item.spot.set(Some(spot));
            (self.events.moved)(which, spot);
        }
    }

    fn touch(&self, which: Which, corner: Option<usize>, input: Input) {
        let room = self.room();
        let item = self.item(which);
        match input {
            Input::Down(at) => {
                self.select(which);
                *self.hold.borrow_mut() = Some(Hold { from: at, start: item.frame.get(), corner });
                self.last_lines.set((None, None));
                self.tools.hide();
                if self.grid_on.get() && corner.is_none() {
                    self.draw_grid(None, None, item.frame.get());
                    self.lines.show();
                }
            }
            Input::Drag(at) => {
                let Some((from, start, corner)) = self.hold.borrow().as_ref().map(|h| (h.from, h.start, h.corner)) else {
                    return;
                };
                let (dx, dy) = (at.x - from.x, at.y - from.y);
                let frame = if let Some(corner) = corner {
                    start.resize(corner, dx, dy, room)
                } else {
                    let frame = Frame { x: start.x + dx, y: start.y + dy, ..start }.inside(room);
                    if self.grid_on.get() {
                        let (frame, x, y) = frame.snap(room);
                        // The grid covers the display, so it is drawn again only for a change.
                        if self.last_lines.replace((x, y)) != (x, y) {
                            if x.is_some() || y.is_some() {
                                (self.events.snapped)();
                            }
                            self.draw_grid(x, y, frame);
                        }
                        frame
                    } else {
                        frame
                    }
                };
                item.frame.set(frame);
                self.arrange();
            }
            Input::Up(_) => {
                if self.hold.borrow_mut().take().is_some() {
                    self.lines.hide();
                    self.arrange();
                    self.save(which);
                }
            }
            Input::Key { code, text, command, shift } => {
                let step = if shift { 10.0 } else { 1.0 };
                let (dx, dy) = match VIRTUAL_KEY(code) {
                    VK_LEFT => (-step, 0.0),
                    VK_RIGHT => (step, 0.0),
                    VK_DOWN => (0.0, step),
                    VK_UP => (0.0, -step),
                    VK_ESCAPE => return self.deselect(),
                    _ => {
                        if command && !text.is_empty() {
                            (self.events.key)(text);
                        }
                        return;
                    }
                };
                let frame = item.frame.get();
                item.frame.set(Frame { x: frame.x + dx, y: frame.y + dy, ..frame }.inside(room));
                self.arrange();
                self.save(which);
            }
            // A click somewhere else took the keys. Our own tools never take them.
            Input::Lost if self.selected.get() == Some(which) => self.deselect(),
            Input::Told => {
                let picture = self.eye.borrow().as_ref().and_then(Camera::take);
                if let (Which::Camera, Some(picture)) = (which, picture) {
                    *item.content.borrow_mut() = Some(picture);
                    self.paint(which);
                }
            }
            _ => {}
        }
    }

    fn touch_corner(&self, input: Input) {
        let Some(which) = self.selected.get() else { return };
        let corner = match &input {
            Input::Down(at) => {
                let frame = self.item(which).frame.get();
                let at = self.local(*at);
                let x = at.x - frame.x > frame.width / 2.0;
                let y = at.y - frame.y > frame.height / 2.0;
                Some(x as usize + 2 * y as usize)
            }
            _ => None,
        };
        self.touch(which, corner, input);
    }

    /// Counted as the frames are.
    fn local(&self, at: Point) -> Point {
        let desk = self.desk.get();
        Point { x: at.x - desk.frame.origin.x, y: at.y - desk.frame.origin.y - desk.bar }
    }

    fn select(&self, which: Which) {
        if !self.editable.get() {
            return;
        }
        if self.selected.replace(Some(which)) != Some(which) {
            self.places_open.set(false);
        }
        self.item(which).sheet.take_keys();
        self.arrange();
        self.corners.show();
    }

    pub fn deselect(&self) {
        self.selected.set(None);
        self.places_open.set(false);
        self.over.set(None);
        self.corners.hide();
        self.tools.hide();
    }

    fn radius(&self, which: Which) -> f64 {
        match (which, self.shape.get()) {
            (Which::Picture, _) => 14.0,
            (_, Shape::Circle) => self.camera.frame.get().width / 2.0,
            _ => 26.0,
        }
    }

    fn canvas(&self, f: Frame) -> Canvas {
        Canvas::new(f.x, f.y, f.width, f.height, self.desk.get().scale)
    }

    fn put(&self, sheet: &Sheet, mut canvas: Canvas) {
        let desk = self.desk.get();
        canvas.corner.1 += desk.bar;
        sheet.draw(&desk, &canvas);
    }

    /// Draws one of the two with its content.
    fn paint(&self, which: Which) {
        let item = self.item(which);
        let (frame, scale) = (item.frame.get(), self.desk.get().scale);
        if frame.width <= 1.0 || !item.shown.get() {
            return;
        }
        let mut canvas = self.canvas(frame);
        let side = |v: f64| (v * scale).round().max(1.0) as u32;
        let empty = || {
            // Dark blue until the camera has a picture.
            let mut dark = Pixmap::new(2, 2).expect("a size above zero");
            dark.fill(color(0x0b1433, 1.0));
            dark
        };
        let content = item.content.borrow();
        let dark = if content.is_none() { Some(empty()) } else { None };
        let from = content.as_ref().or(dark.as_ref()).expect("one of the two");
        let made = framed(from, side(frame.width), side(frame.height), self.radius(which), scale);
        canvas.stamp(&made, frame.x, frame.y);
        self.put(&item.sheet, canvas);
    }

    /// Puts every window where its frame says.
    fn arrange(&self) {
        self.paint(Which::Camera);
        self.paint(Which::Picture);
        let Some(which) = self.selected.get() else { return };
        let frame = self.item(which).frame.get();
        let sizing = self.hold.borrow().as_ref().is_some_and(|h| h.corner.is_some());
        self.draw_corners(frame, which, sizing);
        if self.hold.borrow().is_none() {
            self.build_tools(which, frame);
        }
    }

    /// The blue ring, four corners to drag, and the size while resizing.
    fn draw_corners(&self, frame: Frame, which: Which, sizing: bool) {
        const AROUND: f64 = 36.0;
        let mut canvas = self.canvas(Frame {
            x: frame.x - AROUND,
            y: frame.y - AROUND,
            width: frame.width + AROUND * 2.0,
            height: frame.height + AROUND * 2.0,
        });
        let blue = color(0x1f55e6, 1.0);
        let ring = round(frame.x - 1.0, frame.y - 1.0, frame.width + 2.0, frame.height + 2.0, self.radius(which) + 1.0);
        canvas.stroke(&ring, blue, 2.0);
        for i in 0..4 {
            let x = frame.x + if i % 2 == 1 { frame.width } else { 0.0 };
            let y = frame.y + if i > 1 { frame.height } else { 0.0 };
            // A nearly clear square makes the corner easy to catch.
            canvas.fill(&round(x - 13.0, y - 13.0, 26.0, 26.0, 0.0), color(0xffffff, 0.02));
            canvas.fill(&round(x - 5.0, y - 5.0, 10.0, 10.0, 5.0), color(0xffffff, 1.0));
            canvas.stroke(&round(x - 4.2, y - 4.2, 8.4, 8.4, 4.2), blue, 1.5);
        }
        if sizing {
            let size = format!("{:.0} × {:.0}", frame.width, frame.height);
            self.tag(&mut canvas, &size, frame.x + frame.width / 2.0, frame.y - AROUND + 4.0);
        }
        self.put(&self.corners, canvas);
    }

    /// Small white words on dark blue, with their middle at `x`.
    fn tag(&self, canvas: &mut Canvas, words: &str, x: f64, y: f64) {
        let scale = self.desk.get().scale;
        let words = line(words, 12.5 * scale, (260.0 * scale) as u32);
        let (w, h) = (words.width() as f64 / scale, words.height() as f64 / scale);
        canvas.fill(&round(x - w / 2.0 - 9.0, y, w + 18.0, 22.0, 10.0), color(0x0b1433, 1.0));
        canvas.stamp(&words, x - w / 2.0, y + (22.0 - h) / 2.0);
    }

    fn draw_grid(&self, x: Option<f64>, y: Option<f64>, frame: Frame) {
        let room = self.room();
        let mut canvas = self.canvas(Frame { x: 0.0, y: 0.0, width: room.width, height: room.height });
        let (across, down) = room.lines();
        let mut marks = Vec::new();
        for x in across {
            for y in down {
                marks.extend([((x - 4.0, y), (x + 4.0, y)), ((x, y - 4.0), (x, y + 4.0))]);
            }
        }
        let mut held = Vec::new();
        if let Some(x) = x {
            let end = frame.y + frame.height;
            held.extend([((x, frame.y - 22.0), (x, frame.y - 5.0)), ((x, end + 5.0), (x, end + 22.0))]);
        }
        if let Some(y) = y {
            let end = frame.x + frame.width;
            held.extend([((frame.x - 22.0, y), (frame.x - 5.0, y)), ((end + 5.0, y), (end + 22.0, y))]);
        }
        for (list, width, tint) in
            [(&marks, 3.6, 0xffffff), (&marks, 1.4, 0x1f55e6), (&held, 4.0, 0xffffff), (&held, 2.0, 0xd1301f)]
        {
            for (from, to) in list {
                canvas.line(*from, *to, color(tint, 1.0), width);
            }
        }
        self.put(&self.lines, canvas);
    }

    fn build_tools(&self, which: Which, frame: Frame) {
        const SIDE: f64 = 36.0;
        const PAD: f64 = 4.0;
        const DOT: f64 = 30.0;
        /// Room for the name of the button under the pointer.
        const NAME: f64 = 28.0;
        let tongue = self.tongue.get();
        let mut tools: Vec<(&str, &'static str, bool, Tool)> = match which {
            Which::Camera => [
                (Shape::Circle, CIRCLE, tongue.circle()),
                (Shape::Square, SQUARE, tongue.square()),
                (Shape::Portrait, PORTRAIT, tongue.portrait()),
                (Shape::Wide, WIDE, tongue.wide()),
            ]
            .map(|(shape, icon, label)| (icon, label, self.shape.get() == shape, Tool::Shape(shape)))
            .to_vec(),
            Which::Picture => vec![(CHANGE, tongue.change_picture(), false, Tool::Change)],
        };
        let divider = tools.len();
        tools.push((PLACE, tongue.put(), self.places_open.get(), Tool::Places));
        tools.push((GRID, tongue.grid(), self.grid_on.get(), Tool::Grid));

        let bar = (tools.len() as f64 * SIDE + 9.0 + PAD * 2.0, SIDE + PAD * 2.0);
        let pad = DOT * 3.0 + 12.0;
        let open = self.places_open.get();
        // The nine places sit beside the bar, away from the edge of the display.
        let left = open && frame.x + frame.width / 2.0 >= self.room().width / 2.0;
        let size = if open { (bar.0 + pad + 8.0, pad) } else { bar };
        let room = self.room();
        let above = frame.y + frame.height + 14.0 + size.1 + NAME > room.height - 8.0;
        let bar_x = frame.x + frame.width / 2.0 - bar.0 / 2.0 - if left { pad + 8.0 } else { 0.0 };
        let x = bar_x.clamp(8.0, (room.width - size.0 - 8.0).max(8.0));
        let y = if above { frame.y - 38.0 - size.1 + 14.0 } else { frame.y + frame.height + 14.0 };
        let around = Frame { x: x - 60.0, y: y - NAME, width: size.0 + 120.0, height: size.1 + NAME * 2.0 };
        let mut canvas = self.canvas(around);
        let scale = self.desk.get().scale;
        let dark = is_dark();
        let (paper, ink, words) =
            if dark { (0x141d38, 0xeef2fc, "#eef2fc") } else { (0xfbfcff, 0x0b1433, "#0b1433") };
        let sheet = |canvas: &mut Canvas, x: f64, y: f64, width: f64, height: f64, radius: f64| {
            canvas.fill(&round(x, y, width, height, radius), color(paper, 0.98));
            canvas.stroke(&round(x + 0.5, y + 0.5, width - 1.0, height - 1.0, radius - 0.5), color(ink, 0.16), 1.0);
        };

        let mut buttons = Vec::new();
        let bar_at = (x + if left { pad + 8.0 } else { 0.0 }, y + if above { size.1 - bar.1 } else { 0.0 });
        sheet(&mut canvas, bar_at.0, bar_at.1, bar.0, bar.1, bar.1 / 2.0);
        for (i, (icon, label, on, tool)) in tools.into_iter().enumerate() {
            let x = bar_at.0 + PAD + i as f64 * SIDE + if i >= divider { 9.0 } else { 0.0 };
            let place = Frame { x, y: bar_at.1 + PAD, width: SIDE, height: SIDE };
            let face = round(place.x, place.y, SIDE, SIDE, SIDE / 2.0);
            if on {
                canvas.fill(&face, color(if dark { 0x2b56da } else { 0x1238b0 }, 1.0));
            } else if self.over.get() == Some(i) {
                canvas.fill(&face, color(ink, 0.08));
            }
            let icon = symbol(icon, if on { "#fff" } else { words }, (20.0 * scale).round() as u32);
            canvas.stamp(&icon, place.x + 8.0, place.y + 8.0);
            buttons.push(Button { place, tool, label });
        }
        let hair = bar_at.0 + PAD + divider as f64 * SIDE + 4.0;
        canvas.fill(&round(hair, bar_at.1 + 12.0, 1.0, 20.0, 0.0), color(ink, 0.14));

        if open {
            let x = if left { x } else { x + bar.0 + 8.0 };
            sheet(&mut canvas, x, y, pad, pad, 16.0);
            for i in 0..9 {
                let (column, row) = ((i % 3) as f64, (i / 3) as f64);
                let place = Frame { x: x + 6.0 + column * DOT, y: y + 6.0 + row * DOT, width: DOT, height: DOT };
                if self.over.get() == Some(buttons.len()) {
                    canvas.fill(&round(place.x, place.y, DOT, DOT, 10.0), color(ink, 0.08));
                }
                let dot = round(place.x + 11.5, place.y + 11.5, 7.0, 7.0, 3.5);
                canvas.fill(&dot, color(if dark { 0xa7b1cb } else { 0x4b5674 }, 1.0));
                buttons.push(Button { place, tool: Tool::Place(i), label: tongue.place(i) });
            }
        }
        if let Some(button) = self.over.get().and_then(|i| buttons.get(i)) {
            let y = if above { y - NAME } else { y + size.1 + 6.0 };
            self.tag(&mut canvas, button.label, button.place.x + button.place.width / 2.0, y);
        }
        *self.buttons.borrow_mut() = buttons;
        self.put(&self.tools, canvas);
        if !self.tools.is_shown() {
            self.tools.show();
        }
    }

    fn touch_tools(&self, input: Input) {
        let find = |at: Point| {
            let at = self.local(at);
            let on = |f: Frame| at.x >= f.x && at.y >= f.y && at.x < f.x + f.width && at.y < f.y + f.height;
            self.buttons.borrow().iter().position(|b| on(b.place))
        };
        let over = match input {
            Input::Move(at) => find(at),
            Input::Leave => None,
            Input::Up(at) => {
                let tool = find(at).map(|i| self.buttons.borrow()[i].tool);
                if let (Some(tool), Some(me)) = (tool, self.me.upgrade()) {
                    // The bar is built again, which must not happen inside its own click.
                    after(Duration::ZERO, move || me.use_tool(tool));
                }
                return;
            }
            _ => return,
        };
        if self.over.replace(over) != over
            && let Some(which) = self.selected.get()
        {
            self.build_tools(which, self.item(which).frame.get());
        }
    }

    fn use_tool(&self, tool: Tool) {
        let Some(which) = self.selected.get() else { return };
        match tool {
            Tool::Shape(shape) => {
                self.set_shape(shape);
                (self.events.shape)(shape);
            }
            Tool::Change => (self.events.choose_picture)(),
            Tool::Places => {
                self.places_open.set(!self.places_open.get());
                self.arrange();
            }
            Tool::Grid => {
                self.set_grid(!self.grid_on.get());
                (self.events.grid)(self.grid_on.get());
            }
            Tool::Place(index) => {
                let item = self.item(which);
                item.frame.set(item.frame.get().at(index, self.room()));
                self.places_open.set(false);
                self.over.set(None);
                self.arrange();
                self.save(which);
            }
        }
    }
}

#[derive(Clone, Copy)]
enum Tool {
    Shape(Shape),
    Change,
    Places,
    Grid,
    Place(usize),
}

// The same drawings as in ui/src/icons.ts.
const CIRCLE: &str = r#"<circle cx="12" cy="12" r="7.5"/>"#;
const SQUARE: &str = r#"<rect x="5" y="5" width="14" height="14" rx="4"/>"#;
const PORTRAIT: &str = r#"<rect x="7" y="4" width="10" height="16" rx="3.5"/>"#;
const WIDE: &str = r#"<rect x="3.5" y="7" width="17" height="10" rx="3.5"/>"#;
const CHANGE: &str = r#"<path d="M5 9a7.5 7.5 0 0 1 13.5-1.5M19 15a7.5 7.5 0 0 1-13.5 1.5M19 4v4h-4M5 20v-4h4"/>"#;
const GRID: &str = r#"<path d="M4 9.3h16M4 14.7h16M9.3 4v16M14.7 4v16"/>"#;
const PLACE: &str = r#"<circle cx="6" cy="6" r="1.2"/><circle cx="12" cy="6" r="1.2"/><circle cx="18" cy="6" r="1.2"/><circle cx="6" cy="12" r="1.2"/><circle cx="12" cy="12" r="1.8" fill="currentColor"/><circle cx="18" cy="12" r="1.2"/><circle cx="6" cy="18" r="1.2"/><circle cx="12" cy="18" r="1.2"/><circle cx="18" cy="18" r="1.2"/>"#;

// Choosing files

static CHOOSING: AtomicUsize = AtomicUsize::new(0);

/// Gets the choice of the person, or nothing when they changed their mind.
pub type Reply = Box<dyn FnOnce(Option<PathBuf>) + Send>;

/// Windows shows its own window for choosing a file.
pub fn is_choosing(_: Main) -> bool {
    CHOOSING.load(Ordering::Relaxed) > 0
}

const PICTURES: &str = "*.png;*.jpg;*.jpeg;*.heic;*.webp;*.gif;*.bmp;*.tif;*.tiff";
const EVERYTHING: &str = "*.png;*.jpg;*.jpeg;*.heic;*.webp;*.gif;*.bmp;*.tif;*.tiff;*.mp4;*.mov;*.m4v;*.m4a;*.mp3;*.wav";

/// The pages set the pointer themselves here.
pub fn point(_: Main, _: bool) {}

/// Lets the person choose a picture file.
pub fn choose_file(_: Main, only_pictures: bool, reply: Reply) {
    let kinds = if only_pictures { PICTURES } else { EVERYTHING };
    ask(FileOpenDialog, reply, move |dialog| {
        let (name, kinds) = (wide(kinds), wide(kinds));
        let filter = COMDLG_FILTERSPEC { pszName: PCWSTR(name.as_ptr()), pszSpec: PCWSTR(kinds.as_ptr()) };
        unsafe { dialog.SetFileTypes(&[filter]) }
    })
}

/// A folder of the person's choice.
pub fn choose_folder(_: Main, now: &Path, button: &str, reply: Reply) {
    let (now, button) = (now.to_path_buf(), button.to_string());
    ask(FileOpenDialog, reply, move |dialog| unsafe {
        dialog.SetOptions(dialog.GetOptions()? | FOS_PICKFOLDERS | FOS_FORCEFILESYSTEM)?;
        start_in(dialog, &now);
        let button = wide(&button);
        dialog.SetOkButtonLabel(PCWSTR(button.as_ptr()))
    })
}

/// Asks where a finished file should go. It starts at the place where the file is now.
pub fn choose_place(_: Main, file: &Path, message: &str, button: &str, reply: Reply) {
    let extension = file.extension().unwrap_or_default().to_string_lossy().into_owned();
    let (file, message, button) = (file.to_path_buf(), message.to_string(), button.to_string());
    ask(FileSaveDialog, reply, move |dialog| unsafe {
        let (title, button, end) = (wide(&message), wide(&button), wide(&extension));
        let kinds = wide(&format!("*.{extension}"));
        let filter = COMDLG_FILTERSPEC { pszName: PCWSTR(kinds.as_ptr()), pszSpec: PCWSTR(kinds.as_ptr()) };
        dialog.SetFileTypes(&[filter])?;
        dialog.SetDefaultExtension(PCWSTR(end.as_ptr()))?;
        dialog.SetTitle(PCWSTR(title.as_ptr()))?;
        dialog.SetOkButtonLabel(PCWSTR(button.as_ptr()))?;
        if let (Some(folder), Some(name)) = (file.parent(), file.file_name()) {
            start_in(dialog, folder);
            let name = wide(&name.to_string_lossy());
            dialog.SetFileName(PCWSTR(name.as_ptr()))?;
        }
        Ok(())
    })
}

fn start_in(dialog: &IFileDialog, folder: &Path) {
    let name = wide_path(folder);
    unsafe {
        if let Ok(item) = SHCreateItemFromParsingName::<_, _, IShellItem>(PCWSTR(name.as_ptr()), None) {
            let _ = dialog.SetFolder(&item);
        }
    }
}

/// The window has a thread of its own, so everything else goes on while it is open.
fn ask(
    kind: windows::core::GUID,
    reply: Reply,
    prepare: impl FnOnce(&IFileDialog) -> windows::core::Result<()> + Send + 'static,
) {
    CHOOSING.fetch_add(1, Ordering::Relaxed);
    std::thread::spawn(move || {
        let chosen = choose(&kind, prepare);
        CHOOSING.fetch_sub(1, Ordering::Relaxed);
        reply(chosen);
    });
}

fn choose(
    kind: &windows::core::GUID,
    prepare: impl FnOnce(&IFileDialog) -> windows::core::Result<()>,
) -> Option<PathBuf> {
    let chosen = unsafe {
        let _ = OleInitialize(None);
        CoCreateInstance::<_, IFileDialog>(kind, None, CLSCTX_INPROC_SERVER).and_then(|dialog| {
            prepare(&dialog)?;
            dialog.Show(None)?;
            let name = dialog.GetResult()?.GetDisplayName(SIGDN_FILESYSPATH)?;
            let path = PathBuf::from(name.to_string().unwrap_or_default());
            CoTaskMemFree(Some(name.0 as *const _));
            Ok(path)
        })
    };
    match chosen {
        Ok(path) => Some(path),
        // Closing it without a choice is an answer too.
        Err(e) => {
            if e.code() != windows::Win32::Foundation::ERROR_CANCELLED.to_hresult() {
                eprintln!("choosing a file: {}", text(e));
            }
            None
        }
    }
}
