//! Presses Ctrl+V for the person, in the app that is in front.

use boncuk_core::Result;
use windows::Win32::UI::Input::KeyboardAndMouse::*;

use crate::view::Main;

/// The front app must have its keys back already.
pub fn paste(_: Main) -> Result<()> {
    let press = |key: VIRTUAL_KEY, up: bool| INPUT {
        r#type: INPUT_KEYBOARD,
        Anonymous: INPUT_0 {
            ki: KEYBDINPUT { wVk: key, dwFlags: if up { KEYEVENTF_KEYUP } else { KEYBD_EVENT_FLAGS(0) }, ..Default::default() },
        },
    };
    // Alt+1 chose it, and Alt may still be held down. Ctrl+Alt+V would be another command.
    let mut keys: Vec<INPUT> = [VK_MENU, VK_SHIFT, VK_LWIN, VK_RWIN]
        .into_iter()
        .filter(|key| unsafe { GetAsyncKeyState(key.0 as i32) } < 0)
        .map(|key| press(key, true))
        .collect();
    keys.extend([press(VK_CONTROL, false), press(VK_V, false), press(VK_V, true), press(VK_CONTROL, true)]);
    let sent = unsafe { SendInput(&keys, size_of::<INPUT>() as i32) };
    if sent as usize == keys.len() { Ok(()) } else { Err("Windows did not take the keys".into()) }
}
