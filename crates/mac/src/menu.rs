//! The bead as an icon in the menu bar, for when it is in the way.

use std::cell::Cell;

use objc2::rc::Retained;
use objc2::runtime::NSObject;
use objc2::{DefinedClass, MainThreadMarker, MainThreadOnly, define_class, msg_send, sel};
use objc2_app_kit::{NSAccessibilityButtonRole, NSCursor, NSEvent, NSMenu, NSMenuItem, NSStatusBar, NSStatusItem};
use objc2_core_foundation::CGPoint;
use objc2_foundation::NSString;

use crate::view::{Input, TouchView, flip, rect, svg};

const CALM: &str = include_str!("../../../design/icon/boncuk-menu.svg");
const LIVE: &str = include_str!("../../../design/icon/boncuk-recording.svg");

pub struct MenuIcon {
    mtm: MainThreadMarker,
    item: Retained<NSStatusItem>,
}

impl MenuIcon {
    pub fn new(mtm: MainThreadMarker, label: &str, press: impl Fn() + 'static, menu: impl Fn() + 'static) -> Self {
        let item = NSStatusBar::systemStatusBar().statusItemWithLength(30.0);
        // macOS remembers where the person has dragged it to.
        item.setAutosaveName(Some(&NSString::from_str("boncuk")));
        let icon = Self { mtm, item };
        icon.set_live(false);
        if let Some(button) = icon.item.button(mtm) {
            let held = Cell::new(false);
            let view = TouchView::new(mtm, move |input| {
                match input {
                    // A click with Control opens the menu and lets go later.
                    Input::Down(_) => held.set(true),
                    Input::Up(_) if held.replace(false) => press(),
                    Input::Press => press(),
                    Input::Menu => menu(),
                    _ => {}
                }
            });
            view.setFrame(rect(0.0, 0.0, button.bounds().size.width, button.bounds().size.height));
            view.set_cursor(NSCursor::pointingHandCursor());
            view.describe(unsafe { NSAccessibilityButtonRole }, label);
            button.addSubview(&view);
            button.setToolTip(Some(&NSString::from_str(label)));
        }
        icon
    }

    /// The middle of the lower edge, on the main display.
    pub fn place(&self) -> Option<CGPoint> {
        let frame = flip(self.mtm, self.item.button(self.mtm)?.window()?.frame());
        Some(CGPoint::new(frame.origin.x + frame.size.width / 2.0, frame.origin.y + frame.size.height))
    }

    pub fn set_live(&self, live: bool) {
        if let Some(button) = self.item.button(self.mtm) {
            let image = svg(if live { LIVE } else { CALM });
            // macOS draws it white or black, like every other icon up there.
            image.setTemplate(!live);
            image.setSize(objc2_core_foundation::CGSize::new(17.0, 19.6));
            button.setImage(Some(&image));
        }
    }
}

/// Shows a menu at the pointer and waits. `None` in the list draws a line. Returns the
/// place of the choice in the list.
pub fn choose(mtm: MainThreadMarker, items: &[Option<&str>]) -> Option<usize> {
    let menu = NSMenu::new(mtm);
    let target = Target::new(mtm);
    for (i, item) in items.iter().enumerate() {
        let Some(label) = item else {
            menu.addItem(&NSMenuItem::separatorItem(mtm));
            continue;
        };
        let item = NSMenuItem::new(mtm);
        item.setTitle(&NSString::from_str(label));
        item.setTag(i as isize);
        unsafe {
            item.setTarget(Some(&target));
            item.setAction(Some(sel!(chosen:)));
        }
        menu.addItem(&item);
    }
    menu.popUpMenuPositioningItem_atLocation_inView(None, NSEvent::mouseLocation(), None);
    target.ivars().get()
}

define_class!(
    // SAFETY: NSObject may be subclassed, and there is no Drop.
    #[unsafe(super(NSObject))]
    #[thread_kind = MainThreadOnly]
    #[ivars = Cell<Option<usize>>]
    struct Target;

    impl Target {
        #[unsafe(method(chosen:))]
        fn chosen(&self, item: &NSMenuItem) {
            self.ivars().set(Some(item.tag() as usize));
        }
    }
);

impl Target {
    fn new(mtm: MainThreadMarker) -> Retained<Self> {
        unsafe { msg_send![super(Self::alloc(mtm).set_ivars(Cell::new(None))), init] }
    }
}

impl Drop for MenuIcon {
    fn drop(&mut self) {
        NSStatusBar::systemStatusBar().removeStatusItem(&self.item);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_item_that_is_clicked_is_the_answer() {
        // SAFETY: nothing here is shown, and only this test touches it.
        let mtm = unsafe { MainThreadMarker::new_unchecked() };
        let target = Target::new(mtm);
        let item = NSMenuItem::new(mtm);
        item.setTag(4);
        let _: () = unsafe { msg_send![&target, chosen: &*item] };
        assert_eq!(target.ivars().get(), Some(4));
    }
}
