//! The windows that Boncuk draws itself, and the displays they are on.
//!
//! Points here work as on the Mac: a display has its size in points, which are larger
//! than pixels on a sharp display. Windows only knows pixels across all displays, so a
//! point is counted from the corner of its display, and that corner stays in pixels.
//! No two displays can overlap this way.

use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::marker::PhantomData;
use std::path::PathBuf;
use std::rc::Rc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Condvar, Mutex};
use std::time::Duration;

use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Dwm::DwmFlush;
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::HiDpi::*;
use windows::Win32::UI::Input::KeyboardAndMouse::*;
use windows::Win32::UI::Shell::{DragAcceptFiles, DragFinish, DragQueryFileW, HDROP};
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::{BOOL, PCWSTR, w};

use crate::paint::{Canvas, Pixmap};
use crate::win::now;

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Point {
    pub x: f64,
    pub y: f64,
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Size {
    pub width: f64,
    pub height: f64,
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Rect {
    pub origin: Point,
    pub size: Size,
}

impl Point {
    pub fn new(x: f64, y: f64) -> Self {
        Self { x, y }
    }
}

pub fn rect(x: f64, y: f64, width: f64, height: f64) -> Rect {
    Rect { origin: Point { x, y }, size: Size { width, height } }
}

pub fn holds(r: Rect, p: Point) -> bool {
    p.x >= r.origin.x && p.y >= r.origin.y && p.x <= r.origin.x + r.size.width && p.y <= r.origin.y + r.size.height
}

/// Proof of being on the main thread, where all windows live.
#[derive(Clone, Copy, Debug)]
pub struct Main(PhantomData<*const ()>);

impl Main {
    /// The first call decides which thread that is.
    pub fn new() -> Option<Self> {
        static FIRST: std::sync::OnceLock<std::thread::ThreadId> = std::sync::OnceLock::new();
        let here = std::thread::current().id();
        let main = *FIRST.get_or_init(|| {
            // The app is told this by Tauri already, and then it cannot be told again.
            let _ = unsafe { SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2) };
            here
        });
        (main == here).then_some(Self(PhantomData))
    }
}

/// A display, in our way of counting.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Desk {
    pub id: u32,
    pub frame: Rect,
    /// Room taken at the top. A taskbar may be there.
    pub bar: f64,
    pub notch: bool,
    pub scale: f64,
    pub refresh: isize,
}

impl Desk {
    pub fn find(main: Main) -> Option<Self> {
        Self::all(main).first().copied()
    }

    pub fn at(main: Main, point: Point) -> Option<Self> {
        Self::all(main).into_iter().find(|d| holds(d.frame, point))
    }

    pub fn with_id(main: Main, id: u32) -> Option<Self> {
        Self::all(main).into_iter().find(|d| d.id == id)
    }

    /// Every display, the main one first.
    pub fn all(_: Main) -> Vec<Self> {
        desks()
    }

    /// Where a point of this display is among all pixels.
    pub fn pixel(&self, x: f64, y: f64) -> (i32, i32) {
        let at = |v: f64, corner: f64| (corner + (v - corner) * self.scale).round() as i32;
        (at(x, self.frame.origin.x), at(y, self.frame.origin.y))
    }

    pub fn point(&self, x: i32, y: i32) -> Point {
        let at = |v: i32, corner: f64| corner + (v as f64 - corner) / self.scale;
        Point { x: at(x, self.frame.origin.x), y: at(y, self.frame.origin.y) }
    }

    /// Everything on this display, in pixels.
    pub fn pixels(&self) -> RECT {
        let (left, top) = (self.frame.origin.x as i32, self.frame.origin.y as i32);
        let side = |v: f64| (v * self.scale).round() as i32;
        RECT { left, top, right: left + side(self.frame.size.width), bottom: top + side(self.frame.size.height) }
    }
}

/// The displays, also from other threads. The main one comes first.
pub fn desks() -> Vec<Desk> {
    unsafe extern "system" fn each(monitor: HMONITOR, _: HDC, _: *mut RECT, found: LPARAM) -> BOOL {
        // SAFETY: `found` is the list below, which lives until the call returns.
        let found = unsafe { &mut *(found.0 as *mut Vec<(bool, Desk)>) };
        let mut about = MONITORINFOEXW::default();
        about.monitorInfo.cbSize = size_of::<MONITORINFOEXW>() as u32;
        if !unsafe { GetMonitorInfoW(monitor, (&raw mut about).cast()) }.as_bool() {
            return TRUE;
        }
        let (all, work) = (about.monitorInfo.rcMonitor, about.monitorInfo.rcWork);
        let (mut dpi, mut other) = (96, 96);
        let _ = unsafe { GetDpiForMonitor(monitor, MDT_EFFECTIVE_DPI, &mut dpi, &mut other) };
        let scale = dpi as f64 / 96.0;
        let mut mode = DEVMODEW { dmSize: size_of::<DEVMODEW>() as u16, ..Default::default() };
        let known =
            unsafe { EnumDisplaySettingsW(PCWSTR(about.szDevice.as_ptr()), ENUM_CURRENT_SETTINGS, &mut mode) }.as_bool();
        let side = |a: i32, b: i32| (b - a) as f64 / scale;
        let desk = Desk {
            id: monitor.0 as usize as u32,
            frame: rect(all.left as f64, all.top as f64, side(all.left, all.right), side(all.top, all.bottom)),
            bar: side(all.top, work.top),
            notch: false,
            scale,
            refresh: if known { mode.dmDisplayFrequency.max(1) as isize } else { 60 },
        };
        found.push((about.monitorInfo.dwFlags & MONITORINFOF_PRIMARY != 0, desk));
        TRUE
    }
    let mut found: Vec<(bool, Desk)> = Vec::new();
    let _ = unsafe { EnumDisplayMonitors(None, None, Some(each), LPARAM(&raw mut found as isize)) };
    found.sort_by_key(|(main, _)| !main);
    found.into_iter().map(|(_, desk)| desk).collect()
}

/// The display that shows most of a box of pixels, or the nearest one.
pub fn desk_under(r: RECT) -> Option<Desk> {
    let id = unsafe { MonitorFromRect(&r, MONITOR_DEFAULTTONEAREST) }.0 as usize as u32;
    desks().into_iter().find(|d| d.id == id)
}

/// A box of pixels in points, counted on the display that shows most of it.
pub fn points(r: RECT) -> Option<Rect> {
    let desk = desk_under(r)?;
    let at = desk.point(r.left, r.top);
    Some(rect(at.x, at.y, (r.right - r.left) as f64 / desk.scale, (r.bottom - r.top) as f64 / desk.scale))
}

/// The other way round. The middle of the box says on which display it is.
pub fn pixels(r: Rect) -> Option<(Desk, RECT)> {
    let middle = Point { x: r.origin.x + r.size.width / 2.0, y: r.origin.y + r.size.height / 2.0 };
    let all = desks();
    let desk = *all.iter().find(|d| holds(d.frame, middle)).or(all.first())?;
    let (left, top) = desk.pixel(r.origin.x, r.origin.y);
    let (right, bottom) = desk.pixel(r.origin.x + r.size.width, r.origin.y + r.size.height);
    Some((desk, RECT { left, top, right, bottom }))
}

pub fn pointer(_: Main) -> Point {
    let mut at = POINT::default();
    if unsafe { GetCursorPos(&mut at) }.is_err() {
        // A locked screen has no pointer for us.
        return Point { x: f64::MIN / 4.0, y: f64::MIN / 4.0 };
    }
    let desk = desk_under(RECT { left: at.x, top: at.y, right: at.x + 1, bottom: at.y + 1 });
    desk.map_or(Point { x: at.x as f64, y: at.y as f64 }, |d| d.point(at.x, at.y))
}

pub fn reduce_motion() -> bool {
    let mut on = TRUE;
    let asked = unsafe {
        SystemParametersInfoW(SPI_GETCLIENTAREAANIMATION, 0, Some((&raw mut on).cast()), SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS(0))
    };
    asked.is_ok() && !on.as_bool()
}

// Timers

thread_local! {
    static LATER: RefCell<HashMap<usize, Box<dyn FnOnce()>>> = RefCell::default();
}

/// Runs on the main thread after a while.
pub fn after(delay: Duration, work: impl FnOnce() + 'static) {
    unsafe extern "system" fn due(_: HWND, _: u32, id: usize, _: u32) {
        let _ = unsafe { KillTimer(None, id) };
        let work = LATER.with_borrow_mut(|l| l.remove(&id));
        if let Some(work) = work {
            work();
        }
    }
    let id = unsafe { SetTimer(None, 0, delay.as_millis().min(i32::MAX as u128) as u32, Some(due)) };
    if id != 0 {
        LATER.with_borrow_mut(|l| l.insert(id, Box::new(work)));
    }
}

// Windows

#[derive(Clone, Debug, PartialEq)]
pub enum Input {
    Down(Point),
    Drag(Point),
    Up(Point),
    Move(Point),
    /// The right button.
    Menu,
    /// `command` is Ctrl, which does here what ⌘ does on the Mac.
    Key { code: u16, text: String, command: bool, shift: bool },
    Drop(PathBuf),
    /// A new picture is due on the display. The time since the last one.
    Frame(f64),
    /// A message that another thread sent with `Sheet::sender`.
    Told,
    /// The pointer went away.
    Leave,
    /// Another window has the keys now.
    Lost,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Hand {
    Arrow,
    Finger,
    Cross,
    Move,
}

const FRAME: u32 = WM_APP + 1;
const TOLD: u32 = WM_APP + 2;
/// WM_MOUSELEAVE.
const LEFT: u32 = 0x02a3;

type Handler = Rc<dyn Fn(Input)>;

/// What the window procedure needs. Windows keeps the address.
struct Behind {
    handler: Handler,
    hand: Cell<Hand>,
    held: Cell<bool>,
    inside: Cell<bool>,
    last: Cell<f64>,
    pulse: Arc<Pulse>,
}

/// Lets a thread knock once for each picture of the display, and sleep in between.
#[derive(Default)]
struct Pulse {
    on: Mutex<bool>,
    changed: Condvar,
    /// The last knock was not answered yet.
    waiting: AtomicBool,
    gone: AtomicBool,
}

/// A clear window that floats over everything, shows one picture, and never takes the
/// place of the app in front. Clicks go through where the picture is clear.
pub struct Sheet {
    hwnd: HWND,
    behind: Box<Behind>,
    pulsing: Cell<bool>,
    strength: Cell<u8>,
}

impl Sheet {
    pub fn new(_: Main, handler: impl Fn(Input) + 'static) -> Self {
        let behind = Box::new(Behind {
            handler: Rc::new(handler),
            hand: Cell::new(Hand::Arrow),
            held: Cell::new(false),
            inside: Cell::new(false),
            last: Cell::new(0.0),
            pulse: Arc::default(),
        });
        let style = WS_EX_LAYERED | WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE;
        let hwnd = unsafe {
            CreateWindowExW(style, class(), w!("Boncuk"), WS_POPUP, 0, 0, 1, 1, None, None, None, None).expect("Windows gives us a window")
        };
        // SAFETY: the box stays where it is until the window is destroyed in `drop`.
        unsafe { SetWindowLongPtrW(hwnd, GWLP_USERDATA, &raw const *behind as isize) };
        Self { hwnd, behind, pulsing: Cell::new(false), strength: Cell::new(255) }
    }

    pub fn id(&self) -> u32 {
        self.hwnd.0 as usize as u32
    }

    pub fn handle(&self) -> HWND {
        self.hwnd
    }

    /// Shows this picture, whose corner is counted from the corner of the display.
    pub fn draw(&self, desk: &Desk, canvas: &Canvas) {
        let (x, y) = desk.pixel(desk.frame.origin.x + canvas.corner.0, desk.frame.origin.y + canvas.corner.1);
        self.show_pixels(x, y, &canvas.pixels);
    }

    /// How much of the next picture is seen, from 0 to 1.
    pub fn set_strength(&self, strength: f64) {
        self.strength.set((strength.clamp(0.0, 1.0) * 255.0).round() as u8);
    }

    fn show_pixels(&self, x: i32, y: i32, picture: &Pixmap) {
        let size = SIZE { cx: picture.width() as i32, cy: picture.height() as i32 };
        unsafe {
            let screen = GetDC(None);
            let memory = CreateCompatibleDC(Some(screen));
            if let Some((bitmap, bytes)) = bitmap(size.cx, size.cy) {
                to_bgra(picture.data(), bytes);
                let old = SelectObject(memory, bitmap.into());
                let blend = BLENDFUNCTION {
                    BlendOp: AC_SRC_OVER as u8,
                    BlendFlags: 0,
                    SourceConstantAlpha: self.strength.get(),
                    AlphaFormat: AC_SRC_ALPHA as u8,
                };
                let (at, zero) = (POINT { x, y }, POINT::default());
                let _ = UpdateLayeredWindow(
                    self.hwnd,
                    Some(screen),
                    Some(&at),
                    Some(&size),
                    Some(memory),
                    Some(&zero),
                    COLORREF(0),
                    Some(&blend),
                    ULW_ALPHA,
                );
                SelectObject(memory, old);
                let _ = DeleteObject(bitmap.into());
            }
            let _ = DeleteDC(memory);
            ReleaseDC(None, screen);
        }
    }

    /// Comes in front of our other windows, but does not take the keys.
    pub fn show(&self) {
        let how = SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE | SWP_SHOWWINDOW;
        let _ = unsafe { SetWindowPos(self.hwnd, Some(HWND_TOPMOST), 0, 0, 0, 0, how) };
    }

    pub fn hide(&self) {
        let _ = unsafe { ShowWindow(self.hwnd, SW_HIDE) };
    }

    pub fn is_shown(&self) -> bool {
        unsafe { IsWindowVisible(self.hwnd) }.as_bool()
    }

    pub fn take_keys(&self) {
        // Windows gives the keys only to a window that may come in front.
        unsafe {
            let style = GetWindowLongPtrW(self.hwnd, GWL_EXSTYLE);
            SetWindowLongPtrW(self.hwnd, GWL_EXSTYLE, style & !(WS_EX_NOACTIVATE.0 as isize));
            let _ = SetForegroundWindow(self.hwnd);
            let _ = SetFocus(Some(self.hwnd));
        }
    }

    pub fn set_hand(&self, hand: Hand) {
        self.behind.hand.set(hand);
    }

    pub fn accept_files(&self) {
        unsafe { DragAcceptFiles(self.hwnd, true) };
    }

    /// Clicks go through all of it.
    pub fn let_through(&self) {
        unsafe {
            let style = GetWindowLongPtrW(self.hwnd, GWL_EXSTYLE);
            SetWindowLongPtrW(self.hwnd, GWL_EXSTYLE, style | WS_EX_TRANSPARENT.0 as isize);
        }
    }

    /// For another thread, to cause `Input::Told` here.
    pub fn sender(&self) -> impl Fn() + Send + Sync + 'static {
        let hwnd = self.hwnd.0 as usize;
        move || {
            let _ = unsafe { PostMessageW(Some(HWND(hwnd as *mut _)), TOLD, WPARAM(0), LPARAM(0)) };
        }
    }

    /// Asks for `Input::Frame` with every picture of the display, until turned off.
    pub fn animate(&self, on: bool) {
        let pulse = &self.behind.pulse;
        if on && !self.pulsing.replace(true) {
            let (pulse, hwnd) = (pulse.clone(), self.hwnd.0 as usize);
            std::thread::spawn(move || beat(&pulse, hwnd));
        }
        let mut running = pulse.on.lock().unwrap();
        if *running != on {
            *running = on;
            self.behind.last.set(0.0);
            pulse.changed.notify_all();
        }
    }
}

fn beat(pulse: &Pulse, hwnd: usize) {
    loop {
        {
            let mut on = pulse.on.lock().unwrap();
            while !*on && !pulse.gone.load(Ordering::Relaxed) {
                on = pulse.changed.wait(on).unwrap();
            }
        }
        if pulse.gone.load(Ordering::Relaxed) {
            return;
        }
        // Waits for the next picture. Without a display it returns at once.
        let start = now();
        let _ = unsafe { DwmFlush() };
        if now() - start < 0.002 {
            std::thread::sleep(Duration::from_millis(8));
        }
        if !pulse.waiting.swap(true, Ordering::Relaxed) {
            let _ = unsafe { PostMessageW(Some(HWND(hwnd as *mut _)), FRAME, WPARAM(0), LPARAM(0)) };
        }
    }
}

impl Drop for Sheet {
    fn drop(&mut self) {
        self.behind.pulse.gone.store(true, Ordering::Relaxed);
        self.behind.pulse.changed.notify_all();
        unsafe {
            SetWindowLongPtrW(self.hwnd, GWLP_USERDATA, 0);
            let _ = DestroyWindow(self.hwnd);
        }
    }
}

fn class() -> PCWSTR {
    static ONCE: std::sync::Once = std::sync::Once::new();
    const NAME: PCWSTR = w!("BoncukSheet");
    ONCE.call_once(|| unsafe {
        let module = GetModuleHandleW(None).map(Into::into).unwrap_or_default();
        let class = WNDCLASSW { lpfnWndProc: Some(procedure), hInstance: module, lpszClassName: NAME, ..Default::default() };
        RegisterClassW(&class);
    });
    NAME
}

pub fn is_down(key: VIRTUAL_KEY) -> bool {
    unsafe { GetKeyState(key.0 as i32) < 0 }
}

pub fn set_hand(hand: Hand) {
    let name = match hand {
        Hand::Arrow => IDC_ARROW,
        Hand::Finger => IDC_HAND,
        Hand::Cross => IDC_CROSS,
        Hand::Move => IDC_SIZEALL,
    };
    unsafe {
        if let Ok(cursor) = LoadCursorW(None, name) {
            SetCursor(Some(cursor));
        }
    }
}

unsafe extern "system" fn procedure(hwnd: HWND, message: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    let behind = unsafe { GetWindowLongPtrW(hwnd, GWLP_USERDATA) } as *const Behind;
    // SAFETY: set in `Sheet::new`, and cleared before the box goes.
    let Some(behind) = (unsafe { behind.as_ref() }) else { return unsafe { DefWindowProcW(hwnd, message, w, l) } };
    // The handler may drop the sheet. It must not lose itself by that.
    let send = |input: Input| (behind.handler.clone())(input);
    let at = || pointer(Main(PhantomData));
    match message {
        WM_MOUSEACTIVATE => return LRESULT(MA_NOACTIVATE as isize),
        WM_SETCURSOR => {
            set_hand(behind.hand.get());
            return LRESULT(1);
        }
        WM_LBUTTONDOWN => {
            unsafe { SetCapture(hwnd) };
            behind.held.set(true);
            send(Input::Down(at()));
        }
        WM_MOUSEMOVE => {
            if !behind.inside.replace(true) {
                let size = size_of::<TRACKMOUSEEVENT>() as u32;
                let mut track = TRACKMOUSEEVENT { cbSize: size, dwFlags: TME_LEAVE, hwndTrack: hwnd, dwHoverTime: 0 };
                let _ = unsafe { TrackMouseEvent(&mut track) };
            }
            send(if behind.held.get() { Input::Drag(at()) } else { Input::Move(at()) });
        }
        LEFT => {
            behind.inside.set(false);
            send(Input::Leave);
        }
        WM_KILLFOCUS => send(Input::Lost),
        WM_LBUTTONUP if behind.held.replace(false) => {
            let _ = unsafe { ReleaseCapture() };
            send(Input::Up(at()));
        }
        // Somebody else took the mouse, so the button is up for us.
        WM_CAPTURECHANGED if behind.held.replace(false) => send(Input::Up(at())),
        WM_RBUTTONUP => send(Input::Menu),
        WM_KEYDOWN | WM_SYSKEYDOWN => {
            let code = w.0 as u16;
            let letter = unsafe { MapVirtualKeyW(code as u32, MAPVK_VK_TO_CHAR) };
            let text = char::from_u32(letter & 0xffff).filter(|c| !c.is_control()).map(|c| c.to_lowercase().to_string());
            send(Input::Key { code, text: text.unwrap_or_default(), command: is_down(VK_CONTROL), shift: is_down(VK_SHIFT) });
        }
        WM_DROPFILES => {
            let drop = HDROP(w.0 as *mut _);
            let path = dropped(drop).into_iter().find(|path| boncuk_core::library::Media::of(path).is_some());
            unsafe { DragFinish(drop) };
            if let Some(path) = path {
                send(Input::Drop(path));
            }
        }
        FRAME => {
            behind.pulse.waiting.store(false, Ordering::Relaxed);
            if *behind.pulse.on.lock().unwrap() {
                let time = now();
                let last = behind.last.replace(time);
                send(Input::Frame(if last > 0.0 { time - last } else { 1.0 / 60.0 }));
            }
        }
        TOLD => send(Input::Told),
        _ => return unsafe { DefWindowProcW(hwnd, message, w, l) },
    }
    LRESULT(0)
}

/// The files of a drop or of the clipboard.
pub fn dropped(drop: HDROP) -> Vec<PathBuf> {
    use std::os::windows::ffi::OsStringExt;
    let count = unsafe { DragQueryFileW(drop, u32::MAX, None) };
    (0..count)
        .map(|i| {
            let length = unsafe { DragQueryFileW(drop, i, None) } as usize;
            let mut name = vec![0u16; length + 1];
            let written = unsafe { DragQueryFileW(drop, i, Some(&mut name)) } as usize;
            std::ffi::OsString::from_wide(&name[..written]).into()
        })
        .collect()
}

/// A bitmap with four bytes for a pixel, the first line at the top.
pub fn bitmap(width: i32, height: i32) -> Option<(HBITMAP, &'static mut [u8])> {
    let about = BITMAPINFO {
        bmiHeader: BITMAPINFOHEADER {
            biSize: size_of::<BITMAPINFOHEADER>() as u32,
            biWidth: width,
            biHeight: -height,
            biPlanes: 1,
            biBitCount: 32,
            ..Default::default()
        },
        ..Default::default()
    };
    let mut bytes = std::ptr::null_mut();
    // SAFETY: Windows gives as many bytes as the header asks for. They stay until the
    // bitmap is deleted, which the callers do last.
    unsafe {
        let made = CreateDIBSection(None, &about, DIB_RGB_COLORS, &mut bytes, None, 0).ok()?;
        (!bytes.is_null()).then(|| (made, std::slice::from_raw_parts_mut(bytes.cast(), (width * height * 4) as usize)))
    }
}

pub fn to_bgra(from: &[u8], to: &mut [u8]) {
    for (a, b) in from.chunks_exact(4).zip(to.chunks_exact_mut(4)) {
        b.copy_from_slice(&[a[2], a[1], a[0], a[3]]);
    }
}
