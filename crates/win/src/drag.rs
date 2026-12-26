//! Lets a page give something to another app by dragging it out of the window.

use std::path::PathBuf;
use std::time::Duration;

use windows::Win32::Foundation::{DRAGDROP_S_CANCEL, DRAGDROP_S_DROP, DRAGDROP_S_USEDEFAULTCURSORS, HGLOBAL, S_OK};
use windows::Win32::System::Com::*;
use windows::Win32::System::Ole::*;
use windows::Win32::System::SystemServices::{MK_LBUTTON, MODIFIERKEYS_FLAGS};
use windows::Win32::UI::Input::KeyboardAndMouse::{GetAsyncKeyState, VK_LBUTTON, VK_RBUTTON};
use windows::Win32::UI::Shell::SHCreateDataObject;
use windows::Win32::UI::WindowsAndMessaging::{GetSystemMetrics, SM_SWAPBUTTON};
use windows::core::{BOOL, HRESULT, implement};

use crate::clipboard::{drop_files, global, text_bytes};
use crate::host::Page;
use crate::view::{Main, Point, after, pointer};
use crate::win::text;

pub enum Load {
    Text(String),
    Files(Vec<PathBuf>),
}

/// A page asks for a drag a moment after the hand moved. The button may be up again.
pub fn is_button_down() -> bool {
    unsafe {
        // This asks the mouse itself, where left-handed people have the other button.
        let button = if GetSystemMetrics(SM_SWAPBUTTON) != 0 { VK_RBUTTON } else { VK_LBUTTON };
        GetAsyncKeyState(button.0 as i32) < 0
    }
}

#[implement(IDropSource)]
struct Source {
    moved: Box<dyn Fn(Point)>,
}

impl IDropSource_Impl for Source_Impl {
    fn QueryContinueDrag(&self, escape: BOOL, keys: MODIFIERKEYS_FLAGS) -> HRESULT {
        if escape.as_bool() {
            return DRAGDROP_S_CANCEL;
        }
        if keys.0 & MK_LBUTTON.0 == 0 { DRAGDROP_S_DROP } else { S_OK }
    }

    fn GiveFeedback(&self, _: DROPEFFECT) -> HRESULT {
        if let Some(main) = Main::new() {
            (self.moved)(pointer(main));
        }
        DRAGDROP_S_USEDEFAULTCURSORS
    }
}

/// Starts to drag while the left button is down. `ended` hears whether somebody took it.
pub fn start(_: &Page, load: Load, moved: impl Fn(Point) + 'static, ended: impl Fn(bool) + 'static) -> bool {
    // Windows stays in the drag until it ends, so the page gets its answer first.
    after(Duration::ZERO, move || {
        let taken = is_button_down()
            && drag(load, Box::new(moved)).unwrap_or_else(|e| {
                eprintln!("dragging failed: {e}");
                false
            });
        ended(taken);
    });
    true
}

fn drag(load: Load, moved: Box<dyn Fn(Point)>) -> crate::Result<bool> {
    unsafe {
        let _ = OleInitialize(None);
        let (format, bytes) = match &load {
            Load::Text(words) => (CF_UNICODETEXT, text_bytes(words)),
            Load::Files(paths) => (CF_HDROP, drop_files(paths)),
        };
        // The shell's own object keeps any format that it is given.
        let data: IDataObject = SHCreateDataObject(None, None, None::<&IDataObject>).map_err(text)?;
        let held: HGLOBAL = global(&bytes).ok_or("no memory")?;
        let kind = FORMATETC {
            cfFormat: format.0,
            ptd: std::ptr::null_mut(),
            dwAspect: DVASPECT_CONTENT.0,
            lindex: -1,
            tymed: TYMED_HGLOBAL.0 as u32,
        };
        let medium = STGMEDIUM { tymed: TYMED_HGLOBAL.0 as u32, u: STGMEDIUM_0 { hGlobal: held }, ..Default::default() };
        data.SetData(&kind, &medium, true).map_err(text)?;
        let source: IDropSource = Source { moved }.into();
        let mut effect = DROPEFFECT_NONE;
        // Never a move: the history keeps what it gives.
        let end = DoDragDrop(&data, &source, DROPEFFECT_COPY, &mut effect);
        Ok(end == DRAGDROP_S_DROP && effect != DROPEFFECT_NONE)
    }
}
