//! The bead as an icon in the menu bar, for when it is in the way.

use objc2::MainThreadMarker;
use objc2::rc::Retained;
use objc2_app_kit::{NSAccessibilityButtonRole, NSCursor, NSStatusBar, NSStatusItem};
use objc2_foundation::NSString;

use crate::view::{Input, TouchView, rect, svg};

const CALM: &str = include_str!("../../../design/icon/boncuk.svg");
const LIVE: &str = include_str!("../../../design/icon/boncuk-recording.svg");

pub struct MenuIcon {
    mtm: MainThreadMarker,
    item: Retained<NSStatusItem>,
}

impl MenuIcon {
    pub fn new(mtm: MainThreadMarker, label: &str, press: impl Fn() + 'static) -> Self {
        let item = NSStatusBar::systemStatusBar().statusItemWithLength(30.0);
        // macOS remembers where the person has dragged it to.
        item.setAutosaveName(Some(&NSString::from_str("boncuk")));
        let icon = Self { mtm, item };
        icon.set_live(false);
        if let Some(button) = icon.item.button(mtm) {
            let view = TouchView::new(mtm, move |input| {
                if matches!(input, Input::Up(_) | Input::Press) {
                    press();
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

    pub fn set_live(&self, live: bool) {
        if let Some(button) = self.item.button(self.mtm) {
            let image = svg(if live { LIVE } else { CALM });
            image.setSize(objc2_core_foundation::CGSize::new(17.0, 19.6));
            button.setImage(Some(&image));
        }
    }
}

impl Drop for MenuIcon {
    fn drop(&mut self) {
        NSStatusBar::systemStatusBar().removeStatusItem(&self.item);
    }
}
