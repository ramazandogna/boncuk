//! The camera and the picture on the screen, and the tools around them.
//!
//! The two windows are recorded. The grid, the corners and the tools are other
//! windows, which the capture filter leaves out.

use std::cell::{Cell, RefCell};
use std::path::{Path, PathBuf};
use std::rc::{Rc, Weak};

use block2::RcBlock;
use boncuk_core::placement::{Frame, Room, ratio};
use boncuk_core::settings::{Shape, Spot};
use boncuk_core::words::Tongue;
use objc2::rc::Retained;
use objc2::runtime::AnyObject;
use objc2::{MainThreadMarker, MainThreadOnly};
use objc2_app_kit::*;
use objc2_av_foundation::{
    AVCaptureDevice, AVCaptureDeviceInput, AVCaptureSession, AVCaptureVideoPreviewLayer, AVLayerVideoGravityResizeAspectFill,
};
use objc2_core_foundation::{CFRetained, CGPoint};
use objc2_core_graphics::CGMutablePath;
use objc2_foundation::NSString;
use objc2_quartz_core::{CALayer, CAShapeLayer, kCAGravityResizeAspectFill, kCALineCapRound};

use crate::ffi::Shared;
use crate::ffi::url;
use crate::view::{Desk, Input, Panel, TouchView, at_once, rect, set_image, svg};
use crate::{Result, media, picture};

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
    /// A key that is not ours, such as ⌘R while the camera has the keys.
    pub key: Box<dyn Fn(String)>,
}

struct Item {
    panel: Retained<Panel>,
    view: Retained<TouchView>,
    content: RefCell<Option<Retained<CALayer>>>,
    frame: Cell<Frame>,
    ratio: Cell<f64>,
    shown: Cell<bool>,
    spot: Cell<Option<Spot>>,
}

struct Hold {
    from: CGPoint,
    start: Frame,
    corner: Option<usize>,
}

pub struct Overlays {
    mtm: MainThreadMarker,
    desk: Cell<Desk>,
    camera: Item,
    picture: Item,
    session: RefCell<Option<Retained<AVCaptureSession>>>,
    shape: Cell<Shape>,
    tongue: Cell<Tongue>,
    grid_on: Cell<bool>,
    editable: Cell<bool>,
    selected: Cell<Option<Which>>,
    places_open: Cell<bool>,
    hold: RefCell<Option<Hold>>,
    last_lines: Cell<(Option<f64>, Option<f64>)>,
    lines: Retained<Panel>,
    corners: Retained<Panel>,
    corner_view: Retained<TouchView>,
    tools: Retained<Panel>,
    outside: RefCell<Option<Retained<AnyObject>>>,
    events: Events,
}

impl Overlays {
    pub fn new(mtm: MainThreadMarker, desk: Desk, events: Events) -> Rc<Self> {
        Rc::new_cyclic(|me: &Weak<Self>| {
            let item = |which: Which| {
                let me = me.clone();
                let view = TouchView::new(mtm, move |input| {
                    if let Some(me) = me.upgrade() {
                        me.touch(which, None, input);
                    }
                });
                view.set_cursor(NSCursor::openHandCursor());
                let base = view.base();
                base.setMasksToBounds(true);
                base.setBorderColor(Some(&NSColor::whiteColor().CGColor()));
                base.setBorderWidth(2.0);
                base.setBackgroundColor(Some(&color(0x0b1433, 1.0).CGColor()));
                let panel = Panel::floating(mtm, &view, -2);
                panel.setHasShadow(true);
                let ratio = if which == Which::Camera { 1.0 } else { 1.5 };
                let zero = Frame { x: 0.0, y: 0.0, width: 1.0, height: 1.0 };
                Item {
                    panel,
                    view,
                    content: RefCell::default(),
                    frame: Cell::new(zero),
                    ratio: Cell::new(ratio),
                    shown: Cell::new(false),
                    spot: Cell::default(),
                }
            };
            let grid_view = TouchView::new(mtm, |_| {});
            let lines = Panel::floating(mtm, &grid_view, -3);
            lines.setIgnoresMouseEvents(true);
            let corner_owner = me.clone();
            let corner_view = TouchView::new(mtm, move |input| {
                if let Some(me) = corner_owner.upgrade() {
                    me.touch_corner(input);
                }
            });
            let corners = Panel::floating(mtm, &corner_view, -1);
            let tools = Panel::floating(mtm, &TouchView::new(mtm, |_| {}), 0);
            Self {
                mtm,
                desk: Cell::new(desk),
                camera: item(Which::Camera),
                picture: item(Which::Picture),
                session: RefCell::default(),
                shape: Cell::default(),
                tongue: Cell::new(Tongue::En),
                grid_on: Cell::new(true),
                editable: Cell::new(true),
                selected: Cell::default(),
                places_open: Cell::default(),
                hold: RefCell::default(),
                last_lines: Cell::default(),
                lines,
                corners,
                corner_view,
                tools,
                outside: RefCell::default(),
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
        [&self.camera, &self.picture].iter().filter(|i| i.shown.get()).map(|i| i.panel.id()).collect()
    }

    pub fn set_words(&self, tongue: Tongue) {
        self.tongue.set(tongue);
        let role = unsafe { NSAccessibilityImageRole };
        self.camera.view.describe(role, tongue.camera());
        self.picture.view.describe(role, tongue.picture());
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
        let size = (objc2_core_graphics::CGImage::width(Some(&image)), objc2_core_graphics::CGImage::height(Some(&image)));
        let ratio = (size.0 as f64 / size.1.max(1) as f64).clamp(0.2, 5.0);
        let layer = CALayer::new();
        // A CGImage is an object that a layer accepts as its contents.
        unsafe { layer.setContents(Some(&*(&raw const *image).cast::<AnyObject>())) };
        layer.setContentsGravity(unsafe { kCAGravityResizeAspectFill });
        self.picture.fill(&layer);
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
            if on { self.start_camera()? } else { self.stop_camera() }
        }
        item.shown.set(on);
        if on {
            if item.frame.get().width <= 1.0 {
                self.restore(which);
            }
            item.panel.orderFrontRegardless();
            self.arrange();
        } else {
            item.panel.orderOut(None);
            if self.selected.get() == Some(which) {
                self.deselect();
            }
        }
        Ok(())
    }

    fn start_camera(&self) -> Result<()> {
        unsafe {
            let device = AVCaptureDevice::defaultDeviceWithMediaType(media::video()).ok_or("no camera")?;
            let input = AVCaptureDeviceInput::deviceInputWithDevice_error(&device).map_err(|e| crate::ffi::text(&e))?;
            let session = AVCaptureSession::new();
            if !session.canAddInput(&input) {
                return Err("the camera is busy".into());
            }
            session.addInput(&input);
            let layer = AVCaptureVideoPreviewLayer::layerWithSession(&session);
            layer.setVideoGravity(AVLayerVideoGravityResizeAspectFill.unwrap());
            self.camera.fill(&layer);
            // Starting takes a moment and must not hold up the panel.
            let running = Shared(session.clone());
            std::thread::spawn(move || {
                let running = running;
                running.0.startRunning();
            });
            *self.session.borrow_mut() = Some(session);
        }
        Ok(())
    }

    fn stop_camera(&self) {
        if let Some(session) = self.session.borrow_mut().take() {
            let session = Shared(session);
            std::thread::spawn(move || {
                let session = session;
                unsafe { session.0.stopRunning() };
            });
        }
        if let Some(layer) = self.camera.content.borrow_mut().take() {
            layer.removeFromSuperlayer();
        }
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
                self.tools.orderOut(None);
                if self.grid_on.get() && corner.is_none() {
                    self.draw_grid(None, None, item.frame.get());
                    self.lines.orderFrontRegardless();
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
                        if self.last_lines.replace((x, y)) != (x, y) && (x.is_some() || y.is_some()) {
                            (self.events.snapped)();
                        }
                        self.draw_grid(x, y, frame);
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
                    self.lines.orderOut(None);
                    self.arrange();
                    self.save(which);
                }
            }
            Input::Key { code, text, command, shift } => {
                let step = if shift { 10.0 } else { 1.0 };
                let (dx, dy) = match code {
                    123 => (-step, 0.0),
                    124 => (step, 0.0),
                    125 => (0.0, step),
                    126 => (0.0, -step),
                    53 => return self.deselect(),
                    _ => {
                        if command {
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
            _ => {}
        }
    }

    fn touch_corner(&self, input: Input) {
        let Some(which) = self.selected.get() else { return };
        let corner = match &input {
            Input::Down(at) => {
                let frame = self.item(which).frame.get();
                let desk = self.desk.get();
                let x = at.x - desk.frame.origin.x - frame.x > frame.width / 2.0;
                let y = at.y - desk.frame.origin.y - desk.bar - frame.y > frame.height / 2.0;
                Some(x as usize + 2 * y as usize)
            }
            _ => None,
        };
        self.touch(which, corner, input);
    }

    fn select(&self, which: Which) {
        if !self.editable.get() {
            return;
        }
        if self.selected.replace(Some(which)) != Some(which) {
            self.places_open.set(false);
        }
        self.item(which).panel.makeKeyWindow();
        self.arrange();
        if self.outside.borrow().is_none() {
            // Clicks in other apps. Ours are told by `deselect` from the panel.
            let shared = Shared(self as *const Self);
            let block = RcBlock::new(move |_: std::ptr::NonNull<NSEvent>| {
                let shared = &shared;
                // SAFETY: the monitor is removed in `deselect`, and `self` lives as long as the app.
                unsafe { &*shared.0 }.deselect();
            });
            *self.outside.borrow_mut() =
                NSEvent::addGlobalMonitorForEventsMatchingMask_handler(NSEventMask::LeftMouseDown, &block);
        }
    }

    pub fn deselect(&self) {
        if let Some(monitor) = self.outside.borrow_mut().take() {
            unsafe { NSEvent::removeMonitor(&monitor) };
        }
        self.selected.set(None);
        self.places_open.set(false);
        self.corners.orderOut(None);
        self.tools.orderOut(None);
    }

    fn on_desk(&self, f: Frame) -> objc2_core_foundation::CGRect {
        let desk = self.desk.get();
        rect(desk.frame.origin.x + f.x, desk.frame.origin.y + desk.bar + f.y, f.width, f.height)
    }

    /// Puts every window where its frame says.
    fn arrange(&self) {
        for which in [Which::Camera, Which::Picture] {
            let item = self.item(which);
            let frame = item.frame.get();
            if frame.width <= 1.0 {
                continue;
            }
            let radius = match (which, self.shape.get()) {
                (Which::Picture, _) => 14.0,
                (_, Shape::Circle) => frame.width / 2.0,
                _ => 26.0,
            };
            at_once(|| {
                item.panel.place(self.on_desk(frame));
                let base = item.view.base();
                base.setCornerRadius(radius);
                if let Some(content) = &*item.content.borrow() {
                    content.setFrame(rect(0.0, 0.0, frame.width, frame.height));
                }
            });
            item.panel.invalidateShadow();
        }
        let Some(which) = self.selected.get() else { return };
        let frame = self.item(which).frame.get();
        let sizing = self.hold.borrow().as_ref().is_some_and(|h| h.corner.is_some());
        self.draw_corners(frame, which, sizing);
        self.corners.orderFrontRegardless();
        if self.hold.borrow().is_none() {
            self.build_tools(which, frame);
        }
    }

    /// The blue ring, four corners to drag, and the size while resizing.
    fn draw_corners(&self, frame: Frame, which: Which, sizing: bool) {
        const AROUND: f64 = 36.0;
        let view = &self.corner_view;
        clear(view);
        let window = Frame {
            x: frame.x - AROUND,
            y: frame.y - AROUND,
            width: frame.width + AROUND * 2.0,
            height: frame.height + AROUND * 2.0,
        };
        self.corners.place(self.on_desk(window));
        let base = view.base();
        let radius = match (which, self.shape.get()) {
            (Which::Picture, _) => 14.0,
            (_, Shape::Circle) => frame.width / 2.0,
            _ => 26.0,
        };
        at_once(|| {
            let ring = CALayer::new();
            ring.setFrame(rect(AROUND - 2.0, AROUND - 2.0, frame.width + 4.0, frame.height + 4.0));
            ring.setCornerRadius(radius + 2.0);
            ring.setBorderWidth(2.0);
            ring.setBorderColor(Some(&color(0x1f55e6, 1.0).CGColor()));
            base.addSublayer(&ring);
            for i in 0..4 {
                let x = AROUND + if i % 2 == 1 { frame.width } else { 0.0 };
                let y = AROUND + if i > 1 { frame.height } else { 0.0 };
                // A nearly clear square makes the corner easy to catch.
                let reach = CALayer::new();
                reach.setFrame(rect(x - 13.0, y - 13.0, 26.0, 26.0));
                reach.setBackgroundColor(Some(&color(0xffffff, 0.02).CGColor()));
                base.addSublayer(&reach);
                let dot = CALayer::new();
                dot.setFrame(rect(x - 5.0, y - 5.0, 10.0, 10.0));
                dot.setCornerRadius(5.0);
                dot.setBackgroundColor(Some(&NSColor::whiteColor().CGColor()));
                dot.setBorderWidth(1.5);
                dot.setBorderColor(Some(&color(0x1f55e6, 1.0).CGColor()));
                base.addSublayer(&dot);
            }
        });
        if sizing {
            let label =
                NSTextField::labelWithString(&NSString::from_str(&format!("{:.0} × {:.0}", frame.width, frame.height)), self.mtm);
            label.setFont(Some(&NSFont::monospacedDigitSystemFontOfSize_weight(12.5, unsafe { NSFontWeightSemibold })));
            label.setTextColor(Some(&NSColor::whiteColor()));
            label.setAlignment(NSTextAlignment::Center);
            label.setWantsLayer(true);
            let layer = label.layer().expect("asked for one");
            layer.setBackgroundColor(Some(&color(0x0b1433, 1.0).CGColor()));
            layer.setCornerRadius(9.0);
            label.setFrame(rect(AROUND + frame.width / 2.0 - 48.0, 6.0, 96.0, 18.0));
            view.addSubview(&label);
        }
    }

    fn draw_grid(&self, x: Option<f64>, y: Option<f64>, frame: Frame) {
        let room = self.room();
        self.lines.place(self.on_desk(Frame { x: 0.0, y: 0.0, width: room.width, height: room.height }));
        let Some(view) = self.lines.contentView() else { return };
        let Some(base) = view.layer() else { return };
        let marks = CGMutablePath::new();
        let (across, down) = room.lines();
        for x in across {
            for y in down {
                line(&marks, (x - 4.0, y), (x + 4.0, y));
                line(&marks, (x, y - 4.0), (x, y + 4.0));
            }
        }
        let held = CGMutablePath::new();
        if let Some(x) = x {
            line(&held, (x, frame.y - 22.0), (x, frame.y - 5.0));
            line(&held, (x, frame.y + frame.height + 5.0), (x, frame.y + frame.height + 22.0));
        }
        if let Some(y) = y {
            line(&held, (frame.x - 22.0, y), (frame.x - 5.0, y));
            line(&held, (frame.x + frame.width + 5.0, y), (frame.x + frame.width + 22.0, y));
        }
        at_once(|| {
            unsafe { base.setSublayers(None) };
            for (path, width, tint) in
                [(&marks, 3.6, 0xffffff), (&marks, 1.4, 0x1f55e6), (&held, 4.0, 0xffffff), (&held, 2.0, 0xd1301f)]
            {
                base.addSublayer(&stroke(path, width, tint));
            }
        });
    }

    fn build_tools(&self, which: Which, frame: Frame) {
        const SIDE: f64 = 36.0;
        const PAD: f64 = 4.0;
        const DOT: f64 = 30.0;
        let tongue = self.tongue.get();
        let mut buttons: Vec<(&str, &str, bool, Tool)> = match which {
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
        let divider = buttons.len();
        buttons.push((PLACE, tongue.put(), self.places_open.get(), Tool::Places));
        buttons.push((GRID, tongue.grid(), self.grid_on.get(), Tool::Grid));

        let bar = (buttons.len() as f64 * SIDE + 9.0 + PAD * 2.0, SIDE + PAD * 2.0);
        let pad = DOT * 3.0 + 12.0;
        let open = self.places_open.get();
        // The nine places sit beside the bar, away from the edge of the display.
        let left = open && frame.x + frame.width / 2.0 >= self.room().width / 2.0;
        let size = if open { (bar.0 + pad + 8.0, pad) } else { bar };
        let room = self.room();
        let above = frame.y + frame.height + 14.0 + size.1 > room.height - 8.0;
        let bar_x = frame.x + frame.width / 2.0 - bar.0 / 2.0 - if left { pad + 8.0 } else { 0.0 };
        let window = Frame {
            x: bar_x.clamp(8.0, (room.width - size.0 - 8.0).max(8.0)),
            y: if above { frame.y - 38.0 - size.1 + 14.0 } else { frame.y + frame.height + 14.0 },
            width: size.0,
            height: size.1,
        };
        let content = TouchView::new(self.mtm, |_| {});
        self.tools.setContentView(Some(&content));
        self.tools.place(self.on_desk(window));
        let dark = is_dark(&content);

        let bar_at = (if left { pad + 8.0 } else { 0.0 }, if above { size.1 - bar.1 } else { 0.0 });
        glass(self.mtm, &content, rect(bar_at.0, bar_at.1, bar.0, bar.1), bar.1 / 2.0);
        for (i, (icon, label, on, tool)) in buttons.into_iter().enumerate() {
            let x = bar_at.0 + PAD + i as f64 * SIDE + if i >= divider { 9.0 } else { 0.0 };
            let button = self.button(label, on, tool);
            button.setFrame(rect(x, bar_at.1 + PAD, SIDE, SIDE));
            let base = button.base();
            base.setCornerRadius(SIDE / 2.0);
            if on {
                base.setBackgroundColor(Some(&color(if dark { 0x2b56da } else { 0x1238b0 }, 1.0).CGColor()));
            }
            let layer = CALayer::new();
            layer.setFrame(rect(8.0, 8.0, 20.0, 20.0));
            let ink = if on {
                "#fff"
            } else if dark {
                "#eef2fc"
            } else {
                "#0b1433"
            };
            set_image(&layer, &svg(&symbol(icon, ink)), self.desk.get().scale);
            base.addSublayer(&layer);
            content.addSubview(&button);
        }
        let hair = CALayer::new();
        hair.setFrame(rect(bar_at.0 + PAD + divider as f64 * SIDE + 4.0, bar_at.1 + 12.0, 1.0, 20.0));
        hair.setBackgroundColor(Some(&color(if dark { 0xeef2fc } else { 0x0b1433 }, 0.14).CGColor()));
        content.base().addSublayer(&hair);

        if open {
            let x = if left { 0.0 } else { bar.0 + 8.0 };
            glass(self.mtm, &content, rect(x, 0.0, pad, pad), 16.0);
            for i in 0..9 {
                let button = self.button(tongue.place(i), false, Tool::Place(i));
                button.setFrame(rect(x + 6.0 + (i % 3) as f64 * DOT, 6.0 + (i / 3) as f64 * DOT, DOT, DOT));
                let dot = CALayer::new();
                dot.setFrame(rect(11.5, 11.5, 7.0, 7.0));
                dot.setCornerRadius(3.5);
                dot.setBackgroundColor(Some(&color(if dark { 0xa7b1cb } else { 0x4b5674 }, 1.0).CGColor()));
                button.base().addSublayer(&dot);
                content.addSubview(&button);
            }
        }
        self.tools.orderFrontRegardless();
    }

    fn button(&self, label: &str, on: bool, tool: Tool) -> Retained<TouchView> {
        let me = Shared(self as *const Self);
        let button = TouchView::new(self.mtm, move |input| {
            if matches!(input, Input::Up(_) | Input::Press) {
                // SAFETY: the button is ours, and we live as long as the app.
                let me = unsafe { &*me.0 };
                // The bar is built again, which must not happen inside its own click.
                crate::view::after(std::time::Duration::ZERO, move || me.use_tool(tool));
            }
        });
        button.describe(unsafe { NSAccessibilityButtonRole }, label);
        button.setToolTip(Some(&NSString::from_str(label)));
        button.setAccessibilitySelected(on);
        button.set_cursor(NSCursor::pointingHandCursor());
        button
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

impl Item {
    fn fill(&self, layer: &CALayer) {
        let base = self.view.base();
        if let Some(old) = self.content.borrow_mut().take() {
            old.removeFromSuperlayer();
        }
        base.insertSublayer_atIndex(layer, 0);
        let frame = self.frame.get();
        at_once(|| layer.setFrame(rect(0.0, 0.0, frame.width, frame.height)));
        *self.content.borrow_mut() = Some(layer.retain_layer());
    }
}

trait RetainLayer {
    fn retain_layer(&self) -> Retained<CALayer>;
}

impl RetainLayer for CALayer {
    fn retain_layer(&self) -> Retained<CALayer> {
        objc2::Message::retain(self)
    }
}

fn clear(view: &TouchView) {
    for old in view.subviews().iter() {
        old.removeFromSuperview();
    }
    at_once(|| unsafe { view.base().setSublayers(None) });
}

pub(crate) fn color(hex: u32, alpha: f64) -> Retained<NSColor> {
    let part = |shift: u32| ((hex >> shift) & 0xff) as f64 / 255.0;
    NSColor::colorWithSRGBRed_green_blue_alpha(part(16), part(8), part(0), alpha)
}

fn line(path: &CGMutablePath, from: (f64, f64), to: (f64, f64)) {
    unsafe {
        CGMutablePath::move_to_point(Some(path), std::ptr::null(), from.0, from.1);
        CGMutablePath::add_line_to_point(Some(path), std::ptr::null(), to.0, to.1);
    }
}

fn stroke(path: &CFRetained<CGMutablePath>, width: f64, tint: u32) -> Retained<CAShapeLayer> {
    let layer = CAShapeLayer::new();
    layer.setPath(Some(path));
    layer.setLineWidth(width);
    layer.setLineCap(unsafe { kCALineCapRound });
    layer.setFillColor(None);
    layer.setStrokeColor(Some(&color(tint, 1.0).CGColor()));
    layer
}

pub(crate) fn is_dark(view: &NSView) -> bool {
    view.effectiveAppearance().name().to_string().contains("Dark")
}

fn glass(mtm: MainThreadMarker, parent: &NSView, frame: objc2_core_foundation::CGRect, radius: f64) {
    let view = NSVisualEffectView::initWithFrame(NSVisualEffectView::alloc(mtm), frame);
    view.setMaterial(NSVisualEffectMaterial::Popover);
    view.setState(NSVisualEffectState::Active);
    view.setBlendingMode(NSVisualEffectBlendingMode::BehindWindow);
    view.setWantsLayer(true);
    if let Some(layer) = view.layer() {
        layer.setCornerRadius(radius);
        layer.setMasksToBounds(true);
    }
    parent.addSubview(&view);
}

fn symbol(paths: &str, ink: &str) -> String {
    format!(
        "<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"40\" height=\"40\" viewBox=\"0 0 24 24\" fill=\"none\" \
         stroke=\"{ink}\" stroke-width=\"1.6\" stroke-linecap=\"round\" stroke-linejoin=\"round\">{}</svg>",
        paths.replace("currentColor", ink)
    )
}

// The same drawings as in ui/src/icons.ts.
const CIRCLE: &str = r#"<circle cx="12" cy="12" r="7.5"/>"#;
const SQUARE: &str = r#"<rect x="5" y="5" width="14" height="14" rx="4"/>"#;
const PORTRAIT: &str = r#"<rect x="7" y="4" width="10" height="16" rx="3.5"/>"#;
const WIDE: &str = r#"<rect x="3.5" y="7" width="17" height="10" rx="3.5"/>"#;
const CHANGE: &str = r#"<path d="M5 9a7.5 7.5 0 0 1 13.5-1.5M19 15a7.5 7.5 0 0 1-13.5 1.5M19 4v4h-4M5 20v-4h4"/>"#;
const GRID: &str = r#"<path d="M4 9.3h16M4 14.7h16M9.3 4v16M14.7 4v16"/>"#;
const PLACE: &str = r#"<circle cx="6" cy="6" r="1.2"/><circle cx="12" cy="6" r="1.2"/><circle cx="18" cy="6" r="1.2"/><circle cx="6" cy="12" r="1.2"/><circle cx="12" cy="12" r="1.8" fill="currentColor"/><circle cx="18" cy="12" r="1.2"/><circle cx="6" cy="18" r="1.2"/><circle cx="12" cy="18" r="1.2"/><circle cx="18" cy="18" r="1.2"/>"#;

thread_local!(static CHOOSING: Cell<usize> = const { Cell::new(0) });

/// Gets the choice of the person, or nothing when they changed their mind.
pub type Reply = Box<dyn FnOnce(Option<PathBuf>) + Send>;

/// macOS shows its own window for choosing a file.
pub fn is_choosing(_: MainThreadMarker) -> bool {
    CHOOSING.get() > 0
}

/// Shows the hand that says that something can be pressed.
pub fn point(_: MainThreadMarker, on: bool) {
    if on { NSCursor::pointingHandCursor() } else { NSCursor::arrowCursor() }.set();
}

/// Lets the person choose a picture file.
pub fn choose_file(mtm: MainThreadMarker, only_pictures: bool, reply: Reply) {
    let panel = NSOpenPanel::openPanel(mtm);
    panel.setCanChooseDirectories(false);
    panel.setAllowsMultipleSelection(false);
    let names: &[&str] = if only_pictures {
        &["public.image"]
    } else {
        &[
            "public.image",
            "public.mpeg-4",
            "com.apple.quicktime-movie",
            "public.mp3",
            "com.apple.m4a-audio",
            "com.microsoft.waveform-audio",
        ]
    };
    let types: Vec<_> =
        names.iter().filter_map(|n| objc2_uniform_type_identifiers::UTType::typeWithIdentifier(&NSString::from_str(n))).collect();
    panel.setAllowedContentTypes(&objc2_foundation::NSArray::from_retained_slice(&types));
    let chosen = panel.clone();
    show(mtm, &panel, move || Some(chosen.URLs().firstObject()?.path()?.to_string().into()), reply);
}

/// A folder of the person's choice.
pub fn choose_folder(mtm: MainThreadMarker, now: &Path, button: &str, reply: Reply) {
    let panel = NSOpenPanel::openPanel(mtm);
    panel.setCanChooseDirectories(true);
    panel.setCanChooseFiles(false);
    panel.setCanCreateDirectories(true);
    panel.setPrompt(Some(&NSString::from_str(button)));
    panel.setDirectoryURL(Some(&url(now)));
    let chosen = panel.clone();
    show(mtm, &panel, move || Some(chosen.URLs().firstObject()?.path()?.to_string().into()), reply);
}

/// Asks where a finished file should go. It starts at the place where the file is now.
pub fn choose_place(mtm: MainThreadMarker, file: &Path, message: &str, button: &str, reply: Reply) {
    let panel = NSSavePanel::savePanel(mtm);
    panel.setMessage(Some(&NSString::from_str(message)));
    panel.setPrompt(Some(&NSString::from_str(button)));
    panel.setCanCreateDirectories(true);
    if let (Some(folder), Some(name)) = (file.parent(), file.file_name()) {
        panel.setDirectoryURL(Some(&url(folder)));
        panel.setNameFieldStringValue(&NSString::from_str(&name.to_string_lossy()));
    }
    let extension = file.extension().unwrap_or_default().to_string_lossy().into_owned();
    if let Some(kind) = objc2_uniform_type_identifiers::UTType::typeWithFilenameExtension(&NSString::from_str(&extension)) {
        panel.setAllowedContentTypes(&objc2_foundation::NSArray::from_retained_slice(&[kind]));
    }
    let chosen = panel.clone();
    show(mtm, &panel, move || Some(chosen.URL()?.path()?.to_string().into()), reply);
}

/// Everything else goes on while the window is open. A modal one held the whole app, and
/// when it opened on another desktop, Boncuk seemed to be dead.
fn show(
    mtm: MainThreadMarker,
    panel: &NSSavePanel,
    chosen: impl Fn() -> Option<PathBuf> + 'static,
    reply: impl FnOnce(Option<PathBuf>) + 'static,
) {
    panel.setLevel(NSStatusWindowLevel + 4);
    // On the desktop where the person is, also over an app that fills the display.
    panel.setCollectionBehavior(NSWindowCollectionBehavior::MoveToActiveSpace | NSWindowCollectionBehavior::FullScreenAuxiliary);
    #[allow(deprecated)] // The panel needs our app in front to take the keys.
    NSApplication::sharedApplication(mtm).activateIgnoringOtherApps(true);
    CHOOSING.set(CHOOSING.get() + 1);
    let reply = Cell::new(Some(reply));
    let done = block2::RcBlock::new(move |answer: NSModalResponse| {
        if let Some(reply) = reply.take() {
            CHOOSING.set(CHOOSING.get() - 1);
            reply(if answer == NSModalResponseOK { chosen() } else { None });
        }
    });
    panel.beginWithCompletionHandler(&done);
}
