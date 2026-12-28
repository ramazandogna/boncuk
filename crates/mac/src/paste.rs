//! Presses ⌘V for the person, in the app that is in front. macOS allows this only to apps
//! that the person has turned on under Accessibility.

use std::ffi::c_void;

use boncuk_core::Result;
use objc2::MainThreadMarker;
use objc2_core_foundation::{CFData, CFRetained, CFString};
use objc2_core_graphics::*;

#[link(name = "ApplicationServices", kind = "framework")]
unsafe extern "C" {
    fn AXIsProcessTrusted() -> u8;
}

#[link(name = "Carbon", kind = "framework")]
unsafe extern "C" {
    static kTISPropertyUnicodeKeyLayoutData: &'static CFString;
    fn TISCopyCurrentKeyboardLayoutInputSource() -> *mut c_void;
    fn TISGetInputSourceProperty(source: *mut c_void, key: &CFString) -> *const CFData;
    fn LMGetKbdType() -> u8;
    fn UCKeyTranslate(
        layout: *const u8,
        code: u16,
        action: u16,
        modifiers: u32,
        keyboard: u32,
        options: u32,
        dead: *mut u32,
        most: usize,
        length: *mut usize,
        out: *mut u16,
    ) -> i32;
    fn CFRelease(what: *const c_void);
}

/// Where V is on most keyboards.
const V: u16 = 9;
const COMMAND: u32 = 1;

pub fn allowed() -> bool {
    // SAFETY: neither takes anything.
    unsafe { AXIsProcessTrusted() != 0 || CGPreflightPostEventAccess() }
}

/// macOS shows its question once. The person answers in System Settings.
pub fn ask() -> bool {
    allowed() || CGRequestPostEventAccess()
}

/// The key that makes a V with ⌘. It is elsewhere on a Turkish F or a Dvorak keyboard.
fn key_of_v(_: MainThreadMarker) -> u16 {
    unsafe {
        let source = TISCopyCurrentKeyboardLayoutInputSource();
        if source.is_null() {
            return V;
        }
        let layout = TISGetInputSourceProperty(source, kTISPropertyUnicodeKeyLayoutData);
        let found = layout.as_ref().and_then(|layout| {
            let types = |code: u16| {
                let (mut dead, mut length, mut out) = (0, 0, [0u16; 4]);
                // 3 only asks what the key shows, and 1 leaves dead keys out.
                let done = UCKeyTranslate(
                    layout.byte_ptr(),
                    code,
                    3,
                    COMMAND,
                    LMGetKbdType() as u32,
                    1,
                    &mut dead,
                    4,
                    &mut length,
                    out.as_mut_ptr(),
                );
                done == 0 && length == 1 && out[0] == b'v' as u16
            };
            // The usual one first: some layouts have two.
            std::iter::once(V).chain(0..50).find(|code| types(*code))
        });
        CFRelease(source);
        found.unwrap_or(V)
    }
}

/// The front app must have its keys back already.
pub fn paste(mtm: MainThreadMarker) -> Result<()> {
    if !allowed() {
        return Err("macOS does not let us press keys".into());
    }
    // Of its own, so that a key that is still held down does not mix in.
    let source = CGEventSource::new(CGEventSourceStateID::Private);
    let code = key_of_v(mtm);
    let press = |down| -> Option<CFRetained<CGEvent>> { CGEvent::new_keyboard_event(source.as_deref(), code, down) };
    let (Some(down), Some(up)) = (press(true), press(false)) else { return Err("macOS made no key".into()) };
    for event in [down, up] {
        CGEvent::set_flags(Some(&event), CGEventFlags::MaskCommand);
        CGEvent::post(CGEventTapLocation::SessionEventTap, Some(&event));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Tests do not run on the main thread, where macOS wants this asked.
    #[test]
    #[ignore = "looks at the keyboard of this Mac"]
    fn there_is_a_v_on_this_keyboard() {
        let code = key_of_v(unsafe { MainThreadMarker::new_unchecked() });
        println!("V is key {code}");
        assert!(code < 50);
    }
}
