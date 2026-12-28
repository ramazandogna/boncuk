//! A hand and an eye for trying the real app on a Windows where nobody sits.
//!
//! `look <file.png>`, `move <x> <y>`, `click <x> <y>`, `right <x> <y>`,
//! `drag <x> <y> <x> <y>`, `key <name>...`, `windows`. Places are in pixels.

#[cfg(not(windows))]
fn main() {}

#[cfg(windows)]
fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let words: Vec<&str> = args.iter().map(String::as_str).collect();
    let _ = boncuk_win::view::Main::new();
    hand::run(&words);
}

#[cfg(windows)]
mod hand {
    use std::thread::sleep;
    use std::time::Duration;

    use boncuk_win::picture::{Image, Kind, encode};
    use windows::Win32::Foundation::{HWND, LPARAM, RECT, TRUE};
    use windows::Win32::Graphics::Gdi::*;
    use windows::Win32::UI::Input::KeyboardAndMouse::*;
    use windows::Win32::UI::WindowsAndMessaging::*;
    use windows::core::BOOL;

    pub fn run(words: &[&str]) {
        let at = |i: usize| words[i].parse::<i32>().expect("a number");
        match words[0] {
            "look" => look(words[1]),
            "move" => go(at(1), at(2)),
            "click" => press(at(1), at(2), MOUSEEVENTF_LEFTDOWN, MOUSEEVENTF_LEFTUP),
            "right" => press(at(1), at(2), MOUSEEVENTF_RIGHTDOWN, MOUSEEVENTF_RIGHTUP),
            "drag" => {
                go(at(1), at(2));
                mouse(MOUSEEVENTF_LEFTDOWN);
                for i in 1..=20 {
                    go(at(1) + (at(3) - at(1)) * i / 20, at(2) + (at(4) - at(2)) * i / 20);
                    sleep(Duration::from_millis(12));
                }
                mouse(MOUSEEVENTF_LEFTUP);
            }
            "key" => {
                let keys: Vec<VIRTUAL_KEY> = words[1..].iter().map(|k| key(k)).collect();
                keys.iter().for_each(|k| tap(*k, KEYBD_EVENT_FLAGS(0)));
                keys.iter().rev().for_each(|k| tap(*k, KEYEVENTF_KEYUP));
            }
            "windows" => list(),
            other => panic!("what is {other}?"),
        }
    }

    fn key(name: &str) -> VIRTUAL_KEY {
        match name {
            "ctrl" => VK_CONTROL,
            "alt" => VK_MENU,
            "shift" => VK_SHIFT,
            "esc" => VK_ESCAPE,
            "enter" => VK_RETURN,
            "space" => VK_SPACE,
            "down" => VK_DOWN,
            "up" => VK_UP,
            "f11" => VK_F11,
            "print" => VK_SNAPSHOT,
            letter => VIRTUAL_KEY(letter.to_uppercase().as_bytes()[0] as u16),
        }
    }

    fn tap(key: VIRTUAL_KEY, flags: KEYBD_EVENT_FLAGS) {
        let ki = KEYBDINPUT { wVk: key, dwFlags: flags, ..Default::default() };
        let input = INPUT { r#type: INPUT_KEYBOARD, Anonymous: INPUT_0 { ki } };
        unsafe { SendInput(&[input], size_of::<INPUT>() as i32) };
        sleep(Duration::from_millis(30));
    }

    fn mouse(flags: MOUSE_EVENT_FLAGS) {
        let input = INPUT { r#type: INPUT_MOUSE, Anonymous: INPUT_0 { mi: MOUSEINPUT { dwFlags: flags, ..Default::default() } } };
        unsafe { SendInput(&[input], size_of::<INPUT>() as i32) };
    }

    fn go(x: i32, y: i32) {
        let _ = unsafe { SetCursorPos(x, y) };
        // A real move, so that raw input tells of it too.
        let mi = MOUSEINPUT { dx: 1, dwFlags: MOUSEEVENTF_MOVE, ..Default::default() };
        unsafe { SendInput(&[INPUT { r#type: INPUT_MOUSE, Anonymous: INPUT_0 { mi } }], size_of::<INPUT>() as i32) };
    }

    fn press(x: i32, y: i32, down: MOUSE_EVENT_FLAGS, up: MOUSE_EVENT_FLAGS) {
        go(x, y);
        sleep(Duration::from_millis(300));
        mouse(down);
        sleep(Duration::from_millis(60));
        mouse(up);
    }

    fn look(file: &str) {
        unsafe {
            let (width, height) = (GetSystemMetrics(SM_CXSCREEN), GetSystemMetrics(SM_CYSCREEN));
            let screen = GetDC(None);
            let memory = CreateCompatibleDC(Some(screen));
            let picture = CreateCompatibleBitmap(screen, width, height);
            SelectObject(memory, picture.into());
            BitBlt(memory, 0, 0, width, height, Some(screen), 0, 0, SRCCOPY | CAPTUREBLT).expect("a picture");
            let size = size_of::<BITMAPINFOHEADER>() as u32;
            let head = BITMAPINFOHEADER {
                biSize: size,
                biWidth: width,
                biHeight: -height,
                biPlanes: 1,
                biBitCount: 32,
                ..Default::default()
            };
            let mut about = BITMAPINFO { bmiHeader: head, ..Default::default() };
            let mut bytes = vec![0u8; (width * height * 4) as usize];
            GetDIBits(memory, picture, 0, height as u32, Some(bytes.as_mut_ptr().cast()), &mut about, DIB_RGB_COLORS);
            bytes.iter_mut().skip(3).step_by(4).for_each(|a| *a = 255);
            let png = encode(&Image { width: width as u32, height: height as u32, bytes }, Kind::Png).expect("a PNG");
            std::fs::write(file, png).expect("written");
            println!("{width} x {height} in {file}");
        }
    }

    fn list() {
        unsafe extern "system" fn each(window: HWND, _: LPARAM) -> BOOL {
            let (mut r, mut name) = (RECT::default(), [0u16; 128]);
            unsafe {
                if IsWindowVisible(window).as_bool() {
                    let length = GetWindowTextW(window, &mut name) as usize;
                    let _ = GetWindowRect(window, &mut r);
                    let title = String::from_utf16_lossy(&name[..length]);
                    println!("{title:?} {} {} {} {}", r.left, r.top, r.right - r.left, r.bottom - r.top);
                }
            }
            TRUE
        }
        let _ = unsafe { EnumWindows(Some(each), LPARAM(0)) };
    }
}
