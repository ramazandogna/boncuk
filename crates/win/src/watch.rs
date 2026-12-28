//! Tells where the pointer goes, on the whole screen. Windows sends us a message when
//! the mouse did something, so this costs nothing while it is still. Only the mouse is
//! asked for, never the keys. It also tells when another window comes to the front, or
//! the one in front changes its size.

use std::cell::{Cell, RefCell};

use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Gdi::{GetMonitorInfoW, MONITOR_DEFAULTTONEAREST, MONITORINFO, MonitorFromWindow};
use windows::Win32::UI::Accessibility::{HWINEVENTHOOK, SetWinEventHook, UnhookWinEvent};
use windows::Win32::UI::Input::*;
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::w;

use crate::view::{Main, Point, Rect, pixels, pointer};

pub enum Seen {
    Pointer(Point),
    /// Something that is not ours was clicked.
    Outside,
    /// Another window came to the front, or the one in front changed.
    Front,
}

/// Whose window it is, as far as it matters to us.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Whose {
    /// Explorer, where people fetch a file from.
    Files,
    /// The settings of Windows, where people allow us something.
    Settings,
    Other,
}

const CHANGED: u32 = WM_APP + 11;

thread_local! {
    /// The window that hears of it, and whether it was told already.
    static HEARS: Cell<(HWND, bool)> = Cell::default();
    /// Follows only the app in front. Listening to every window would cost time all day.
    static CLOSER: RefCell<Option<Hook>> = const { RefCell::new(None) };
}

struct Hook(HWINEVENTHOOK);

impl Drop for Hook {
    fn drop(&mut self) {
        let _ = unsafe { UnhookWinEvent(self.0) };
    }
}

type Tell = Box<dyn Fn(Seen)>;

pub struct Watch {
    hwnd: HWND,
    _tell: Box<Tell>,
    _front: Hook,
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
            HEARS.set((hwnd, false));
            let front = hook(EVENT_SYSTEM_FOREGROUND, EVENT_SYSTEM_FOREGROUND, (0, 0));
            come_closer(GetForegroundWindow());
            Self { hwnd, _tell: tell, _front: front }
        }
    }
}

impl Drop for Watch {
    fn drop(&mut self) {
        CLOSER.take();
        HEARS.set(Default::default());
        unsafe {
            SetWindowLongPtrW(self.hwnd, GWLP_USERDATA, 0);
            let _ = DestroyWindow(self.hwnd);
        }
    }
}

fn hook(first: u32, last: u32, (process, thread): (u32, u32)) -> Hook {
    let how = WINEVENT_OUTOFCONTEXT | WINEVENT_SKIPOWNPROCESS;
    Hook(unsafe { SetWinEventHook(first, last, None, Some(happened), process, thread, how) })
}

fn come_closer(window: HWND) {
    let mut process = 0;
    let thread = unsafe { GetWindowThreadProcessId(window, Some(&mut process)) };
    let ours = process == std::process::id();
    CLOSER.set((thread != 0 && !ours).then(|| hook(EVENT_OBJECT_LOCATIONCHANGE, EVENT_OBJECT_LOCATIONCHANGE, (process, thread))));
}

unsafe extern "system" fn happened(_: HWINEVENTHOOK, event: u32, window: HWND, object: i32, _: i32, _: u32, _: u32) {
    if event == EVENT_SYSTEM_FOREGROUND {
        come_closer(window);
    } else if object != OBJID_WINDOW.0 || window != unsafe { GetForegroundWindow() } {
        return;
    }
    // A window that is being dragged says so many times. One message is enough for all.
    let (hears, told) = HEARS.get();
    if !told && !hears.is_invalid() {
        let _ = unsafe { PostMessageW(Some(hears), CHANGED, WPARAM(0), LPARAM(0)) };
        HEARS.set((hears, true));
    }
}

/// The app in front. `None` when that is us or nobody.
pub fn whose_front() -> Option<Whose> {
    let window = unsafe { GetForegroundWindow() };
    (!window.is_invalid() && !is_ours(window)).then(|| whose(window))
}

/// The window under the pointer.
pub fn whose_under(_: Main) -> Whose {
    whose(under())
}

fn whose(window: HWND) -> Whose {
    let mut name = [0u16; 64];
    let length = unsafe { GetClassNameW(window, &mut name) } as usize;
    match String::from_utf16_lossy(&name[..length]).as_str() {
        "CabinetWClass" | "Progman" | "WorkerW" => Whose::Files,
        "ApplicationFrameWindow" => Whose::Settings,
        _ => Whose::Other,
    }
}

/// The app in front fills this display. `None` while one of our own windows is in front.
pub fn is_covered(display: Rect) -> Option<bool> {
    let window = unsafe { GetForegroundWindow() };
    if window.is_invalid() {
        return Some(false);
    }
    if is_ours(window) {
        return None;
    }
    let (mut r, mut about) = (RECT::default(), MONITORINFO { cbSize: size_of::<MONITORINFO>() as u32, ..Default::default() });
    let large = unsafe {
        let _ = GetWindowRect(window, &mut r);
        let _ = GetMonitorInfoW(MonitorFromWindow(window, MONITOR_DEFAULTTONEAREST), &mut about);
        IsZoomed(window).as_bool()
    };
    let all = about.rcMonitor;
    let fills = r.left <= all.left && r.top <= all.top && r.right >= all.right && r.bottom >= all.bottom;
    let here = pixels(display).is_some_and(|(_, d)| d.left < all.right && d.right > all.left && d.top < all.bottom && d.bottom > all.top);
    // The desktop fills the display too, but nobody reads it.
    Some(here && (large || (fills && whose(window) != Whose::Files)))
}

unsafe extern "system" fn procedure(hwnd: HWND, message: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    if message == CHANGED {
        HEARS.set((hwnd, false));
        // SAFETY: set in `new` and cleared before the box goes.
        if let Some(tell) = unsafe { (GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *const Tell).as_ref() } {
            tell(Seen::Front);
        }
    }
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
    is_ours(under())
}

fn under() -> HWND {
    let mut at = POINT::default();
    unsafe {
        let _ = GetCursorPos(&mut at);
        GetAncestor(WindowFromPoint(at), GA_ROOT)
    }
}

fn is_ours(window: HWND) -> bool {
    let mut owner = 0;
    unsafe { GetWindowThreadProcessId(window, Some(&mut owner)) };
    owner == std::process::id()
}
