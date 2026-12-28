//! What Boncuk says in the corner of the screen, while its panel is closed.

use std::cell::RefCell;
use std::sync::mpsc;
use std::time::Duration;

use block2::{DynBlock, RcBlock};
use objc2::rc::Retained;
use objc2::runtime::{Bool, NSObjectProtocol, ProtocolObject};
use objc2::{DefinedClass, MainThreadMarker, MainThreadOnly, define_class, msg_send};
use objc2_foundation::{NSBundle, NSDictionary, NSError, NSObject, NSString};
use objc2_user_notifications::*;

use crate::system::{Grant, open_link};

const LINK: &str = "link";

/// macOS stops a program that asks for this without being an app, such as a test.
fn center() -> Option<Retained<UNUserNotificationCenter>> {
    NSBundle::mainBundle().bundleIdentifier()?;
    Some(UNUserNotificationCenter::currentNotificationCenter())
}

pub fn state() -> Grant {
    let Some(center) = center() else { return Grant::Denied };
    let (tx, rx) = mpsc::channel();
    center.getNotificationSettingsWithCompletionHandler(&RcBlock::new(
        move |settings: std::ptr::NonNull<UNNotificationSettings>| {
            // SAFETY: macOS hands out settings that live during this call.
            let _ = tx.send(unsafe { settings.as_ref() }.authorizationStatus());
        },
    ));
    match rx.recv_timeout(Duration::from_secs(2)) {
        Ok(UNAuthorizationStatus::Denied) => Grant::Denied,
        Ok(UNAuthorizationStatus::NotDetermined) | Err(_) => Grant::Unasked,
        Ok(_) => Grant::Granted,
    }
}

/// Lets macOS ask, and waits for the answer. Not on the main thread.
pub fn ask() -> bool {
    let Some(center) = center() else { return false };
    let (tx, rx) = mpsc::channel();
    let done = RcBlock::new(move |granted: Bool, error: *mut NSError| {
        // SAFETY: macOS gives an error or nothing.
        if let Some(error) = unsafe { error.as_ref() } {
            eprintln!("notifications: {}", error.localizedDescription());
        }
        let _ = tx.send(granted.as_bool());
    });
    center
        .requestAuthorizationWithOptions_completionHandler(UNAuthorizationOptions::Alert | UNAuthorizationOptions::Sound, &done);
    rx.recv_timeout(Duration::from_secs(300)).unwrap_or(false)
}

/// Shows a notification, when the person allowed them. A click opens `link`, or the panel.
pub fn notify(id: &str, title: &str, text: &str, link: Option<&str>) {
    let Some(center) = center().filter(|_| state() == Grant::Granted) else { return };
    let content = UNMutableNotificationContent::new();
    content.setTitle(&NSString::from_str(title));
    content.setBody(&NSString::from_str(text));
    if let Some(link) = link {
        let info = NSDictionary::from_slices(&[&*NSString::from_str(LINK)], &[&*NSString::from_str(link)]);
        // SAFETY: a dictionary of strings is a property list, as macOS wants it.
        unsafe { content.setUserInfo(info.cast_unchecked()) };
    }
    let request = UNNotificationRequest::requestWithIdentifier_content_trigger(&NSString::from_str(id), &content, None);
    let done = RcBlock::new(|error: *mut NSError| {
        // SAFETY: macOS gives an error or nothing.
        if let Some(error) = unsafe { error.as_ref() } {
            eprintln!("the notification was not shown: {}", error.localizedDescription());
        }
    });
    center.addNotificationRequest_withCompletionHandler(&request, Some(&done));
}

struct Clicks {
    open_panel: Box<dyn Fn()>,
}

define_class!(
    // SAFETY: NSObject may be subclassed, and there is no Drop.
    #[unsafe(super(NSObject))]
    #[thread_kind = MainThreadOnly]
    #[ivars = Clicks]
    struct Listener;

    unsafe impl NSObjectProtocol for Listener {}

    unsafe impl UNUserNotificationCenterDelegate for Listener {
        #[unsafe(method(userNotificationCenter:didReceiveNotificationResponse:withCompletionHandler:))]
        fn clicked(&self, _center: &UNUserNotificationCenter, response: &UNNotificationResponse, done: &DynBlock<dyn Fn()>) {
            let info = response.notification().request().content().userInfo();
            let link = info.objectForKey(&NSString::from_str(LINK)).and_then(|l| l.downcast::<NSString>().ok());
            match link {
                Some(link) => open_link(&link.to_string()),
                None => (self.ivars().open_panel)(),
            }
            done.call(());
        }
    }
);

thread_local! {
    /// macOS does not keep it alive.
    static LISTENER: RefCell<Option<Retained<Listener>>> = const { RefCell::new(None) };
}

/// Clicks on notifications come here. Call it once, on the main thread.
pub fn answer_notes(open_panel: impl Fn() + Send + Sync + 'static) {
    let (Some(mtm), Some(center)) = (MainThreadMarker::new(), center()) else { return };
    let listener = Listener::alloc(mtm).set_ivars(Clicks { open_panel: Box::new(open_panel) });
    // SAFETY: NSObject's init takes nothing.
    let listener: Retained<Listener> = unsafe { msg_send![super(listener), init] };
    center.setDelegate(Some(ProtocolObject::from_ref(&*listener)));
    LISTENER.set(Some(listener));
}
