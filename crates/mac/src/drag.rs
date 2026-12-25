//! Lets a page give something to another app by dragging it out of the window.

use std::path::PathBuf;

use boncuk_core::library::Media;
use objc2::rc::Retained;
use objc2::runtime::{NSObject, NSObjectProtocol, ProtocolObject};
use objc2::{AllocAnyThread, DefinedClass, MainThreadMarker, MainThreadOnly, define_class, msg_send};
use objc2_app_kit::*;
use objc2_core_foundation::CGPoint;
use objc2_foundation::*;

use crate::ffi::url;
use crate::view::{flip, pointer, rect, svg};

pub enum Load {
    Text(String),
    Files(Vec<PathBuf>),
}

/// How far a picture reaches while it is dragged.
const LARGEST: f64 = 150.0;
const PAPER: &str = r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 132 56" width="132" height="56"><rect x=".5" y=".5" width="131" height="55" rx="12" fill="#fbfcff" stroke="#0b1433" stroke-opacity=".16"/><path d="M14 17H118M14 28H106M14 39H74" stroke="#1238b0" stroke-opacity=".55" stroke-width="4" stroke-linecap="round"/></svg>"##;

struct Parts {
    /// The pointer went somewhere, from the top left of the main display.
    moved: Box<dyn Fn(CGPoint)>,
    /// It was let go. Whether somebody took it.
    ended: Box<dyn Fn(bool)>,
}

define_class!(
    // SAFETY: NSObject may be subclassed, and there is no Drop.
    #[unsafe(super(NSObject))]
    #[thread_kind = MainThreadOnly]
    #[ivars = Parts]
    struct Source;

    unsafe impl NSObjectProtocol for Source {}

    unsafe impl NSDraggingSource for Source {
        #[unsafe(method(draggingSession:sourceOperationMaskForDraggingContext:))]
        fn allowed(&self, _session: &NSDraggingSession, _context: NSDraggingContext) -> NSDragOperation {
            // Never a move: the history keeps what it gives.
            NSDragOperation::Copy | NSDragOperation::Generic
        }

        #[unsafe(method(draggingSession:movedToPoint:))]
        fn moved(&self, _session: &NSDraggingSession, _at: NSPoint) {
            (self.ivars().moved)(pointer(self.mtm()));
        }

        #[unsafe(method(draggingSession:endedAtPoint:operation:))]
        fn ended(&self, _session: &NSDraggingSession, _at: NSPoint, operation: NSDragOperation) {
            (self.ivars().ended)(operation != NSDragOperation::None);
        }
    }
);

/// A page asks for a drag a moment after the hand moved. The button may be up again.
pub fn is_button_down() -> bool {
    NSEvent::pressedMouseButtons() & 1 == 1
}

/// What is dragged, and how it looks.
type Item = (Retained<ProtocolObject<dyn NSPasteboardWriting>>, Retained<NSImage>);

/// Starts to drag from a view while the left button is down. macOS keeps the source
/// until the end.
pub fn start(view: &NSView, load: Load, moved: impl Fn(CGPoint) + 'static, ended: impl Fn(bool) + 'static) -> bool {
    let mtm = view.mtm();
    let Some(window) = view.window() else { return false };
    let at = window.convertPointFromScreen(flip(mtm, rect(pointer(mtm).x, pointer(mtm).y, 0.0, 0.0)).origin);
    let event = NSEvent::mouseEventWithType_location_modifierFlags_timestamp_windowNumber_context_eventNumber_clickCount_pressure(
        NSEventType::LeftMouseDragged,
        at,
        NSEventModifierFlags::empty(),
        NSProcessInfo::processInfo().systemUptime(),
        window.windowNumber(),
        None,
        0,
        1,
        1.0,
    );
    let Some(event) = event else { return false };
    let writers: Vec<Item> = match load {
        Load::Text(text) => vec![(ProtocolObject::from_retained(NSString::from_str(&text)), svg(PAPER))],
        Load::Files(paths) => paths.iter().map(|path| (ProtocolObject::from_retained(url(path)), face(path))).collect(),
    };
    let place = view.convertPoint_fromView(at, None);
    let items: Vec<_> = writers
        .iter()
        .enumerate()
        .map(|(i, (writer, image))| {
            let item = NSDraggingItem::initWithPasteboardWriter(NSDraggingItem::alloc(), writer);
            let (size, step) = (image.size(), i.min(4) as f64 * 6.0);
            let frame = rect(place.x - size.width / 2.0 + step, place.y - size.height / 2.0 + step, size.width, size.height);
            // SAFETY: an image is one of the contents a dragging item takes.
            unsafe { item.setDraggingFrame_contents(frame, Some(image)) };
            item
        })
        .collect();
    let source = Source::new(mtm, Parts { moved: Box::new(moved), ended: Box::new(ended) });
    let items = NSArray::from_retained_slice(&items);
    // The header promises a session, but there is none when the button was let go just now.
    // SAFETY: the types are those of the method, and the missing answer is allowed for.
    let session: Option<Retained<NSDraggingSession>> =
        unsafe { msg_send![view, beginDraggingSessionWithItems: &*items, event: &*event, source: &*source] };
    if session.is_none() {
        return false;
    }
    // The session does not promise to keep its source, so the end of the drag must find it.
    KEPT.set(Some(source));
    true
}

thread_local!(static KEPT: std::cell::Cell<Option<Retained<Source>>> = const { std::cell::Cell::new(None) });

impl Source {
    fn new(mtm: MainThreadMarker, parts: Parts) -> Retained<Self> {
        let this = Self::alloc(mtm).set_ivars(parts);
        unsafe { msg_send![super(this), init] }
    }
}

/// The picture itself when it is one, else the icon that Finder shows.
fn face(path: &std::path::Path) -> Retained<NSImage> {
    let name = NSString::from_str(&path.to_string_lossy());
    let picture = (Media::of(path) == Some(Media::Picture))
        .then(|| NSImage::initWithContentsOfFile(NSImage::alloc(), &name))
        .flatten()
        .filter(|i| i.size().width >= 1.0 && i.size().height >= 1.0);
    let (image, most) = match picture {
        Some(image) => (image, LARGEST),
        None => (NSWorkspace::sharedWorkspace().iconForFile(&name), 64.0),
    };
    let size = image.size();
    let k = (most / size.width.max(size.height)).min(1.0);
    image.setSize(NSSize::new(size.width * k, size.height * k));
    image
}
