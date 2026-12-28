//! The few AppKit pieces that every window of ours is made of.
//!
//! Points here are in screen points from the top left of the main display, the way
//! ScreenCaptureKit and the design count them. AppKit counts from the bottom.

use std::cell::{Cell, RefCell};
use std::path::PathBuf;
use std::time::Duration;

use objc2::rc::{Allocated, Retained};
use objc2::runtime::{NSObjectProtocol, ProtocolObject};
use objc2::{AllocAnyThread, DefinedClass, MainThreadMarker, MainThreadOnly, define_class, msg_send, sel};
use objc2_app_kit::*;
use objc2_core_foundation::{CFBoolean, CFString, CGPoint, CGRect, CGSize, kCFBooleanTrue};
use objc2_foundation::*;
use objc2_quartz_core::{CADisplayLink, CALayer, CATransaction};

/// Proof of being on the main thread, and a place on the screen. The Windows crate has
/// its own under the same names.
pub type Main = MainThreadMarker;
pub type Point = CGPoint;

pub fn rect(x: f64, y: f64, w: f64, h: f64) -> CGRect {
    CGRect::new(CGPoint::new(x, y), CGSize::new(w, h))
}

#[cfg(debug_assertions)]
thread_local!(static PRETENDED: std::cell::Cell<Option<CGPoint>> = const { std::cell::Cell::new(None) });

/// Puts the pointer somewhere for a trial. Development builds only.
#[cfg(debug_assertions)]
pub fn pretend_pointer(at: Option<CGPoint>) {
    PRETENDED.set(at);
}

/// Where the pointer is now, from the top left of the main display. Not from the
/// event: a window that is being dragged moves under its own events.
pub fn pointer(mtm: MainThreadMarker) -> CGPoint {
    #[cfg(debug_assertions)]
    if let Some(at) = PRETENDED.get() {
        return at;
    }
    flip(mtm, CGRect::new(NSEvent::mouseLocation(), Default::default())).origin
}

/// Turns a rectangle over, between our way of counting and AppKit's.
pub fn flip(mtm: MainThreadMarker, r: CGRect) -> CGRect {
    let height = NSScreen::screens(mtm).firstObject().map_or(0.0, |s| s.frame().size.height);
    rect(r.origin.x, height - r.origin.y - r.size.height, r.size.width, r.size.height)
}

/// Changes layers at once, without the animation AppKit adds by itself.
pub fn at_once(change: impl FnOnce()) {
    CATransaction::begin();
    CATransaction::setDisableActions(true);
    change();
    CATransaction::commit();
}

/// Changes layers over a short time.
pub fn gently(seconds: f64, change: impl FnOnce()) {
    CATransaction::begin();
    CATransaction::setAnimationDuration(if reduce_motion() { 0.0 } else { seconds });
    change();
    CATransaction::commit();
}

/// Lets us change the cursor over our own windows while another app is in front.
/// macOS has no public way for an app that never comes to the front, and without it
/// the bead feels dead. When the function is missing, only the cursor stays as it is.
pub fn cursor_in_background() {
    static ONCE: std::sync::Once = std::sync::Once::new();
    ONCE.call_once(|| {
        type Connection = unsafe extern "C" fn() -> i32;
        type SetProperty = unsafe extern "C" fn(i32, i32, *const CFString, *const CFBoolean) -> i32;
        // SAFETY: both have had these types since Mac OS X 10.5, and are looked up by name.
        unsafe {
            let connection = libc::dlsym(libc::RTLD_DEFAULT, c"CGSMainConnectionID".as_ptr());
            let set = libc::dlsym(libc::RTLD_DEFAULT, c"CGSSetConnectionProperty".as_ptr());
            let Some(yes) = kCFBooleanTrue else { return };
            if connection.is_null() || set.is_null() {
                return;
            }
            let connection = std::mem::transmute::<*mut libc::c_void, Connection>(connection)();
            let set = std::mem::transmute::<*mut libc::c_void, SetProperty>(set);
            let name = CFString::from_static_str("SetsCursorInBackground");
            set(connection, connection, &raw const *name, yes);
        }
    });
}

pub fn reduce_motion() -> bool {
    NSWorkspace::sharedWorkspace().accessibilityDisplayShouldReduceMotion()
}

#[derive(Clone, Debug, PartialEq)]
pub enum Input {
    Down(CGPoint),
    Drag(CGPoint),
    Up(CGPoint),
    Move(CGPoint),
    /// The right button, or a click with Control.
    Menu,
    /// The key as typed without modifiers, with ⌘ and Shift.
    Key {
        code: u16,
        text: String,
        command: bool,
        shift: bool,
    },
    Drop(PathBuf),
    /// A new picture is due on the display. The time since the last one.
    Frame(f64),
    /// VoiceOver pressed it.
    Press,
}

type Handler = Box<dyn Fn(Input)>;

#[derive(Default)]
pub struct Parts {
    handler: RefCell<Option<std::rc::Rc<Handler>>>,
    cursor: RefCell<Option<Retained<NSCursor>>>,
    link: RefCell<Option<Retained<CADisplayLink>>>,
    last: Cell<f64>,
}

define_class!(
    // SAFETY: NSView may be subclassed, and there is no Drop.
    #[unsafe(super(NSView))]
    #[thread_kind = MainThreadOnly]
    #[ivars = Parts]
    pub struct TouchView;

    unsafe impl NSObjectProtocol for TouchView {}

    unsafe impl NSDraggingDestination for TouchView {
        #[unsafe(method(draggingEntered:))]
        fn dragging_entered(&self, info: &ProtocolObject<dyn NSDraggingInfo>) -> NSDragOperation {
            if dropped(info).is_some() { NSDragOperation::Copy } else { NSDragOperation::None }
        }

        #[unsafe(method(performDragOperation:))]
        fn perform_drag(&self, info: &ProtocolObject<dyn NSDraggingInfo>) -> bool {
            let path = dropped(info);
            let good = path.is_some();
            if let Some(path) = path {
                self.send(Input::Drop(path));
            }
            good
        }
    }

    impl TouchView {
        #[unsafe(method_id(initWithFrame:))]
        fn init_with_frame(this: Allocated<Self>, frame: NSRect) -> Retained<Self> {
            let this = this.set_ivars(Parts::default());
            unsafe { msg_send![super(this), initWithFrame: frame] }
        }

        #[unsafe(method(isFlipped))]
        fn is_flipped(&self) -> bool {
            true
        }

        #[unsafe(method(acceptsFirstMouse:))]
        fn accepts_first_mouse(&self, _event: Option<&NSEvent>) -> bool {
            true
        }

        #[unsafe(method(acceptsFirstResponder))]
        fn accepts_first_responder(&self) -> bool {
            true
        }

        #[unsafe(method(mouseDown:))]
        fn mouse_down(&self, event: &NSEvent) {
            let menu = event.modifierFlags().contains(NSEventModifierFlags::Control);
            self.send(if menu { Input::Menu } else { Input::Down(self.pointer()) });
        }

        #[unsafe(method(rightMouseDown:))]
        fn right_mouse_down(&self, _event: &NSEvent) {
            self.send(Input::Menu);
        }

        #[unsafe(method(mouseDragged:))]
        fn mouse_dragged(&self, _event: &NSEvent) {
            self.send(Input::Drag(self.pointer()));
        }

        #[unsafe(method(mouseUp:))]
        fn mouse_up(&self, _event: &NSEvent) {
            self.send(Input::Up(self.pointer()));
        }

        #[unsafe(method(mouseMoved:))]
        fn mouse_moved(&self, _event: &NSEvent) {
            self.send(Input::Move(self.pointer()));
        }

        #[unsafe(method(keyDown:))]
        fn key_down(&self, event: &NSEvent) {
            self.key(event);
        }

        #[unsafe(method(performKeyEquivalent:))]
        fn key_equivalent(&self, event: &NSEvent) -> bool {
            // macOS asks the outermost view first, about every arrow and every ⌘ key. Under
            // a page they belong to the page.
            let ours = self.window().and_then(|w| w.firstResponder()).is_some_and(|first| std::ptr::eq::<()>((&raw const *first).cast(), (&raw const *self).cast()));
            if !ours {
                return unsafe { msg_send![super(self), performKeyEquivalent: event] };
            }
            self.key(event);
            true
        }

        #[unsafe(method(resetCursorRects))]
        fn reset_cursor_rects(&self) {
            if let Some(cursor) = &*self.ivars().cursor.borrow() {
                self.addCursorRect_cursor(self.bounds(), cursor);
            }
        }

        #[unsafe(method(accessibilityPerformPress))]
        fn press(&self) -> bool {
            self.send(Input::Press);
            true
        }

        #[unsafe(method(frameDue:))]
        fn frame_due(&self, link: &CADisplayLink) {
            let now = link.targetTimestamp();
            let last = self.ivars().last.replace(now);
            self.send(Input::Frame(if last > 0.0 { now - last } else { link.duration() }));
        }
    }
);

fn dropped(info: &ProtocolObject<dyn NSDraggingInfo>) -> Option<PathBuf> {
    let board = info.draggingPasteboard();
    let text = board.stringForType(unsafe { NSPasteboardTypeFileURL })?;
    let path: PathBuf = NSURL::URLWithString(&text)?.path()?.to_string().into();
    boncuk_core::library::Media::of(&path).map(|_| path)
}

impl TouchView {
    pub fn new(mtm: MainThreadMarker, handler: impl Fn(Input) + 'static) -> Retained<Self> {
        let view: Retained<Self> = unsafe { msg_send![Self::alloc(mtm), initWithFrame: rect(0.0, 0.0, 1.0, 1.0)] };
        view.setWantsLayer(true);
        *view.ivars().handler.borrow_mut() = Some(std::rc::Rc::new(Box::new(handler)));
        view
    }

    fn send(&self, input: Input) {
        // The handler may cause another event, so nothing stays borrowed.
        let handler = self.ivars().handler.borrow().clone();
        if let Some(handler) = handler {
            handler(input);
        }
    }

    fn pointer(&self) -> CGPoint {
        pointer(self.mtm())
    }

    fn key(&self, event: &NSEvent) {
        let flags = event.modifierFlags();
        self.send(Input::Key {
            code: event.keyCode(),
            text: event.charactersIgnoringModifiers().map(|t| t.to_string().to_lowercase()).unwrap_or_default(),
            command: flags.contains(NSEventModifierFlags::Command),
            shift: flags.contains(NSEventModifierFlags::Shift),
        });
    }

    pub fn set_cursor(&self, cursor: Retained<NSCursor>) {
        *self.ivars().cursor.borrow_mut() = Some(cursor);
        if let Some(window) = self.window() {
            window.invalidateCursorRectsForView(self);
        }
    }

    /// Asks for `Input::Frame` with every picture of the display, until turned off.
    pub fn animate(&self, on: bool) {
        let mut link = self.ivars().link.borrow_mut();
        if on && link.is_none() {
            self.ivars().last.set(0.0);
            let new = unsafe { self.displayLinkWithTarget_selector(self, sel!(frameDue:)) };
            unsafe { new.addToRunLoop_forMode(&NSRunLoop::mainRunLoop(), NSRunLoopCommonModes) };
            *link = Some(new);
        } else if !on && let Some(link) = link.take() {
            link.invalidate();
        }
    }

    pub fn accept_files(&self) {
        self.registerForDraggedTypes(&NSArray::from_slice(&[unsafe { NSPasteboardTypeFileURL }]));
    }

    pub fn track_pointer(&self) {
        let area = unsafe {
            NSTrackingArea::initWithRect_options_owner_userInfo(
                NSTrackingArea::alloc(),
                self.bounds(),
                NSTrackingAreaOptions::MouseMoved | NSTrackingAreaOptions::ActiveAlways | NSTrackingAreaOptions::InVisibleRect,
                Some(self),
                None,
            )
        };
        self.addTrackingArea(&area);
    }

    pub fn describe(&self, role: &NSAccessibilityRole, label: &str) {
        self.setAccessibilityElement(true);
        self.setAccessibilityRole(Some(role));
        self.setAccessibilityLabel(Some(&NSString::from_str(label)));
    }

    pub fn base(&self) -> Retained<CALayer> {
        self.layer().expect("the view wants a layer")
    }
}

define_class!(
    // SAFETY: NSPanel may be subclassed, and there are no fields.
    #[unsafe(super(NSPanel, NSWindow))]
    #[thread_kind = MainThreadOnly]
    #[ivars = Cell<bool>]
    pub struct Panel;

    unsafe impl NSObjectProtocol for Panel {}

    impl Panel {
        // A window without a title bar refuses keys unless told otherwise.
        #[unsafe(method(canBecomeKeyWindow))]
        fn can_become_key(&self) -> bool {
            self.ivars().get()
        }

        #[unsafe(method(canBecomeMainWindow))]
        fn can_become_main(&self) -> bool {
            false
        }
    }
);

impl Panel {
    /// A clear window that floats over every space and never takes the front app's place.
    pub fn floating(mtm: MainThreadMarker, view: &NSView, level: isize) -> Retained<Self> {
        let panel: Retained<Self> = unsafe {
            msg_send![
                super(Self::alloc(mtm).set_ivars(Cell::new(true))),
                initWithContentRect: rect(0.0, 0.0, 1.0, 1.0),
                styleMask: NSWindowStyleMask::Borderless | NSWindowStyleMask::NonactivatingPanel,
                backing: NSBackingStoreType::Buffered,
                defer: false
            ]
        };
        unsafe { panel.setReleasedWhenClosed(false) };
        panel.setOpaque(false);
        panel.setBackgroundColor(Some(&NSColor::clearColor()));
        panel.setHasShadow(false);
        panel.setHidesOnDeactivate(false);
        panel.setLevel(NSStatusWindowLevel + level);
        panel.setAnimationBehavior(NSWindowAnimationBehavior::None);
        panel.setCollectionBehavior(
            NSWindowCollectionBehavior::CanJoinAllSpaces
                | NSWindowCollectionBehavior::FullScreenAuxiliary
                | NSWindowCollectionBehavior::Stationary
                | NSWindowCollectionBehavior::IgnoresCycle,
        );
        panel.setContentView(Some(view));
        panel
    }

    /// When a window of ours closes, macOS gives the keys to another one of ours. One that
    /// has nothing to do with them would take them from the app in front.
    pub fn refuse_keys(&self) {
        self.ivars().set(false);
    }

    pub fn accept_keys(&self) {
        self.ivars().set(true);
    }

    pub fn fade(&self, to: f64, seconds: f64) {
        if reduce_motion() {
            return self.setAlphaValue(to);
        }
        NSAnimationContext::beginGrouping();
        NSAnimationContext::currentContext().setDuration(seconds);
        let moving: Retained<Self> = unsafe { msg_send![self, animator] };
        moving.setAlphaValue(to);
        NSAnimationContext::endGrouping();
    }

    pub fn place(&self, r: CGRect) {
        self.setFrame_display(flip(self.mtm(), r), true);
    }

    pub fn id(&self) -> u32 {
        self.windowNumber() as u32
    }
}

thread_local! {
    /// The window that fills its display, and where it was before.
    static FULL: Cell<Option<(NSInteger, CGRect)>> = const { Cell::new(None) };
}

/// Lets one ordinary window fill its display, or puts it back. The full screen of macOS is
/// made for apps with a title bar and a place in the Dock, and Boncuk has neither.
pub fn fill_display(window: &NSWindow, on: bool) {
    let known = FULL.get().filter(|(number, _)| *number == window.windowNumber());
    match (on, known) {
        (true, None) => {
            let Some(screen) = window.screen().or_else(|| NSScreen::mainScreen(window.mtm())) else { return };
            FULL.set(Some((window.windowNumber(), window.frame())));
            window.setHasShadow(false);
            window.setFrame_display(screen.frame(), true);
            keep_in_front(window, true);
            window.makeKeyAndOrderFront(None);
        }
        (false, Some((_, before))) => {
            FULL.set(None);
            window.setLevel(NSNormalWindowLevel);
            window.setFrame_display(before, true);
            window.setHasShadow(true);
        }
        _ => {}
    }
}

/// A window that fills the display covers the menu bar, the Dock and the bead, but only
/// while the person is in it. Another app must be able to come in front.
pub fn keep_in_front(window: &NSWindow, front: bool) {
    if FULL.get().is_some_and(|(number, _)| number == window.windowNumber()) {
        window.setLevel(if front { NSPopUpMenuWindowLevel + 1 } else { NSNormalWindowLevel });
    }
}

/// The display that carries the bead, in our way of counting.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Desk {
    pub id: u32,
    pub frame: CGRect,
    /// Height of the menu bar, or of the notch when it is taller.
    pub bar: f64,
    pub notch: bool,
    pub scale: f64,
    pub refresh: isize,
}

impl Desk {
    /// The built-in display with a notch when there is one, else the main one.
    pub fn find(mtm: MainThreadMarker) -> Option<Self> {
        let all = Self::all(mtm);
        all.iter().find(|d| d.notch).or(all.first()).copied()
    }

    /// The display that a point is on.
    pub fn at(mtm: MainThreadMarker, point: CGPoint) -> Option<Self> {
        Self::all(mtm).into_iter().find(|d| holds(d.frame, point))
    }

    pub fn with_id(mtm: MainThreadMarker, id: u32) -> Option<Self> {
        Self::all(mtm).into_iter().find(|d| d.id == id)
    }

    /// Every display, the main one first.
    pub fn all(mtm: MainThreadMarker) -> Vec<Self> {
        let describe = |screen: Retained<NSScreen>| {
            let frame = screen.frame();
            let visible = screen.visibleFrame();
            let notch = screen.safeAreaInsets().top;
            Self {
                id: display_id(&screen),
                frame: flip(mtm, frame),
                // Hidden menu bars leave no room, but the bead still hangs from the top.
                bar: (frame.origin.y + frame.size.height - visible.origin.y - visible.size.height).max(notch),
                notch: notch > 0.0,
                scale: screen.backingScaleFactor(),
                refresh: screen.maximumFramesPerSecond(),
            }
        };
        NSScreen::screens(mtm).iter().map(describe).collect()
    }
}

/// The number that Core Graphics and ScreenCaptureKit know a display by.
pub fn display_id(screen: &NSScreen) -> u32 {
    let id = screen.deviceDescription().objectForKey(ns_string!("NSScreenNumber"));
    id.and_then(|id| id.downcast_ref::<NSNumber>().map(|n| n.unsignedIntValue())).unwrap_or(0)
}

pub fn holds(r: CGRect, p: CGPoint) -> bool {
    p.x >= r.origin.x && p.y >= r.origin.y && p.x <= r.origin.x + r.size.width && p.y <= r.origin.y + r.size.height
}

/// Runs on the main thread after a while.
pub fn after(delay: Duration, work: impl FnOnce() + 'static) {
    let work = Cell::new(Some(work));
    let block = block2::RcBlock::new(move |_: std::ptr::NonNull<NSTimer>| {
        if let Some(work) = work.take() {
            work();
        }
    });
    let timer = unsafe { NSTimer::scheduledTimerWithTimeInterval_repeats_block(delay.as_secs_f64(), false, &block) };
    // A long wait may end together with something else the Mac wakes up for.
    if delay.as_secs() > 10 {
        timer.setTolerance(10.0);
    }
}

/// A picture from SVG text. macOS draws it sharp at any size.
pub fn svg(text: &str) -> Retained<NSImage> {
    NSImage::initWithData(NSImage::alloc(), &NSData::with_bytes(text.as_bytes())).expect("our own SVG is valid")
}

pub fn set_image(layer: &CALayer, image: &NSImage, scale: f64) {
    unsafe {
        let contents = image.layerContentsForContentsScale(scale);
        layer.setContents(Some(&contents));
        layer.setContentsScale(scale);
    }
}
