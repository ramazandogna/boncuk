//! The bead as an icon beside the clock, and the menu of the right button.

use std::cell::Cell;

use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Gdi::{CreateBitmap, DeleteObject};
use windows::Win32::UI::Shell::*;
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::{PCWSTR, w};

use crate::paint::icon;
use crate::view::{Main, Point, bitmap, to_bgra};
use crate::win::wide;

const NEWS: u32 = WM_APP + 9;

struct Behind {
    press: Box<dyn Fn()>,
    menu: Box<dyn Fn()>,
    /// Explorer started again and has forgotten its icons.
    again: u32,
    live: Cell<bool>,
    label: Vec<u16>,
}

pub struct MenuIcon {
    hwnd: HWND,
    behind: Box<Behind>,
}

impl MenuIcon {
    pub fn new(_: Main, label: &str, press: impl Fn() + 'static, menu: impl Fn() + 'static) -> Self {
        unsafe {
            let class = WNDCLASSW { lpfnWndProc: Some(procedure), lpszClassName: w!("BoncukIcon"), ..Default::default() };
            RegisterClassW(&class);
            // Not a message-only window: those do not hear that Explorer started again.
            let (style, none) = (WINDOW_EX_STYLE(0), WINDOW_STYLE(0));
            let hwnd = CreateWindowExW(style, w!("BoncukIcon"), w!("Boncuk"), none, 0, 0, 0, 0, None, None, None, None)
                .expect("Windows gives us a window");
            let behind = Box::new(Behind {
                press: Box::new(press),
                menu: Box::new(menu),
                again: RegisterWindowMessageW(w!("TaskbarCreated")),
                live: Cell::new(false),
                label: wide(label),
            });
            SetWindowLongPtrW(hwnd, GWLP_USERDATA, &raw const *behind as isize);
            behind.tell(hwnd, NIM_ADD);
            Self { hwnd, behind }
        }
    }

    /// The bead hangs up again before the panel opens from here, so nobody needs this.
    pub fn place(&self) -> Option<Point> {
        None
    }

    pub fn set_live(&self, live: bool) {
        if self.behind.live.replace(live) != live {
            self.behind.tell(self.hwnd, NIM_MODIFY);
        }
    }
}

impl Behind {
    fn tell(&self, hwnd: HWND, what: NOTIFY_ICON_MESSAGE) {
        let side = unsafe { GetSystemMetrics(SM_CXSMICON) }.max(16) as u32;
        let picture = make_icon(self.live.get(), side);
        let mut about = NOTIFYICONDATAW {
            cbSize: size_of::<NOTIFYICONDATAW>() as u32,
            hWnd: hwnd,
            uID: 1,
            uFlags: NIF_MESSAGE | NIF_ICON | NIF_TIP,
            uCallbackMessage: NEWS,
            hIcon: picture.unwrap_or_default(),
            ..Default::default()
        };
        for (to, from) in about.szTip.iter_mut().zip(self.label.iter().take(127)) {
            *to = *from;
        }
        unsafe {
            let _ = Shell_NotifyIconW(what, &about);
            // Explorer keeps a copy.
            if let Some(picture) = picture {
                let _ = DestroyIcon(picture);
            }
        }
    }
}

fn make_icon(live: bool, side: u32) -> Option<HICON> {
    let (picture, bytes) = bitmap(side as i32, side as i32)?;
    to_bgra(icon(live, side).data(), bytes);
    unsafe {
        // The mask is not used when the picture says itself how clear it is.
        let mask = CreateBitmap(side as i32, side as i32, 1, 1, None);
        let about = ICONINFO { fIcon: TRUE, xHotspot: 0, yHotspot: 0, hbmMask: mask, hbmColor: picture };
        let made = CreateIconIndirect(&about).ok();
        let _ = DeleteObject(mask.into());
        let _ = DeleteObject(picture.into());
        made
    }
}

impl Drop for MenuIcon {
    fn drop(&mut self) {
        self.behind.tell(self.hwnd, NIM_DELETE);
        unsafe {
            SetWindowLongPtrW(self.hwnd, GWLP_USERDATA, 0);
            let _ = DestroyWindow(self.hwnd);
        }
    }
}

unsafe extern "system" fn procedure(hwnd: HWND, message: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    // SAFETY: set in `new` and cleared before the box goes.
    if let Some(behind) = unsafe { (GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *const Behind).as_ref() } {
        match (message, l.0 as u32) {
            (NEWS, WM_LBUTTONUP) => (behind.press)(),
            (NEWS, WM_RBUTTONUP) => (behind.menu)(),
            (again, _) if again == behind.again => behind.tell(hwnd, NIM_ADD),
            _ => {}
        }
    }
    unsafe { DefWindowProcW(hwnd, message, w, l) }
}

/// Shows a menu at the pointer and waits. `None` in the list draws a line. Returns the
/// place of the choice in the list.
pub fn choose(_: Main, items: &[Option<&str>]) -> Option<usize> {
    unsafe {
        let menu = CreatePopupMenu().ok()?;
        for (i, item) in items.iter().enumerate() {
            let _ = match item {
                Some(label) => {
                    // An "&" would underline the next letter.
                    let label = wide(&label.replace('&', "&&"));
                    AppendMenuW(menu, MF_STRING, i + 1, PCWSTR(label.as_ptr()))
                }
                None => AppendMenuW(menu, MF_SEPARATOR, 0, None),
            };
        }
        let (style, small) = (WS_EX_TOOLWINDOW, WS_POPUP);
        let owner = CreateWindowExW(style, w!("STATIC"), w!(""), small, 0, 0, 0, 0, None, None, None, None).ok()?;
        // Without this the menu stays open when the person clicks somewhere else.
        let _ = SetForegroundWindow(owner);
        let mut at = POINT::default();
        let _ = GetCursorPos(&mut at);
        let chosen = TrackPopupMenu(menu, TPM_RETURNCMD | TPM_NONOTIFY | TPM_RIGHTBUTTON, at.x, at.y, None, owner, None);
        let _ = DestroyMenu(menu);
        let _ = DestroyWindow(owner);
        (chosen.0 as usize).checked_sub(1)
    }
}
