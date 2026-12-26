//! Tells where the pointer goes, on the whole screen. Windows sends us a message when
//! the mouse did something, so this costs nothing while it is still. Only the mouse is
//! asked for, never the keys.

use windows::Win32::Foundation::*;
use windows::Win32::UI::Input::*;
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::w;

use crate::view::{Main, Point, pointer};

pub enum Seen {
    Pointer(Point),
    /// Something that is not ours was clicked.
    Outside,
}

type Tell = Box<dyn Fn(Seen)>;

pub struct Watch {
    hwnd: HWND,
    _tell: Box<Tell>,
}

impl Watch {
    pub fn new(_: Main, tell: impl Fn(Seen) + 'static) -> Self {
        let tell: Box<Tell> = Box::new(Box::new(tell));
        unsafe {
            let class = WNDCLASSW { lpfnWndProc: Some(procedure), lpszClassName: w!("BoncukWatch"), ..Default::default() };
            RegisterClassW(&class);
            let hwnd = CreateWindowExW(
                WINDOW_EX_STYLE(0),
                w!("BoncukWatch"),
                w!(""),
                WINDOW_STYLE(0),
                0,
                0,
                0,
                0,
                Some(HWND_MESSAGE),
                None,
                None,
                None,
            )
            .expect("Windows gives us a window");
            SetWindowLongPtrW(hwnd, GWLP_USERDATA, &raw const *tell as isize);
            // The generic desktop page, and the mouse in it.
            let mouse = RAWINPUTDEVICE { usUsagePage: 1, usUsage: 2, dwFlags: RIDEV_INPUTSINK, hwndTarget: hwnd };
            if let Err(e) = RegisterRawInputDevices(&[mouse], size_of::<RAWINPUTDEVICE>() as u32) {
                eprintln!("the eye cannot follow the pointer: {e}");
            }
            Self { hwnd, _tell: tell }
        }
    }
}

impl Drop for Watch {
    fn drop(&mut self) {
        unsafe {
            SetWindowLongPtrW(self.hwnd, GWLP_USERDATA, 0);
            let _ = DestroyWindow(self.hwnd);
        }
    }
}

unsafe extern "system" fn procedure(hwnd: HWND, message: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    if message == WM_INPUT {
        // SAFETY: set in `new` and cleared before the box goes.
        let tell = unsafe { (GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *const Tell).as_ref() };
        if let (Some(tell), Some(clicked)) = (tell, clicked(HRAWINPUT(l.0 as *mut _)))
            && let Some(main) = Main::new()
        {
            tell(Seen::Pointer(pointer(main)));
            if clicked && !on_us() {
                tell(Seen::Outside);
            }
        }
    }
    unsafe { DefWindowProcW(hwnd, message, w, l) }
}

/// Whether a button went down, or `None` when this was not the mouse.
fn clicked(input: HRAWINPUT) -> Option<bool> {
    let mut raw = RAWINPUT::default();
    let mut size = size_of::<RAWINPUT>() as u32;
    let header = size_of::<RAWINPUTHEADER>() as u32;
    let read = unsafe { GetRawInputData(input, RID_INPUT, Some((&raw mut raw).cast()), &mut size, header) };
    if read == u32::MAX || raw.header.dwType != RIM_TYPEMOUSE.0 {
        return None;
    }
    let buttons = unsafe { raw.data.mouse.Anonymous.Anonymous.usButtonFlags } as u32;
    Some(buttons & (RI_MOUSE_LEFT_BUTTON_DOWN | RI_MOUSE_RIGHT_BUTTON_DOWN) != 0)
}

/// The window under the pointer belongs to Boncuk. The pages are drawn by another
/// process, but inside a window of ours.
fn on_us() -> bool {
    let mut at = POINT::default();
    let mut owner = 0;
    unsafe {
        let _ = GetCursorPos(&mut at);
        let window = GetAncestor(WindowFromPoint(at), GA_ROOT);
        GetWindowThreadProcessId(window, Some(&mut owner));
    }
    owner == std::process::id()
}
