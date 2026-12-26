//! Words drawn by Windows, in its own font and with every script it knows.

use windows::Win32::Foundation::{COLORREF, RECT};
use windows::Win32::Graphics::Gdi::*;
use windows::core::w;

use crate::paint::Pixmap;
use crate::view::bitmap;
use crate::win::wide;

/// One line in white, at most `widest` pixels wide.
pub fn line(text: &str, size: f64, widest: u32) -> Pixmap {
    let mut text = wide(text);
    text.pop();
    unsafe {
        let memory = CreateCompatibleDC(None);
        let font = CreateFontW(
            -(size.round() as i32),
            0,
            0,
            0,
            FW_SEMIBOLD.0 as i32,
            0,
            0,
            0,
            DEFAULT_CHARSET,
            OUT_DEFAULT_PRECIS,
            CLIP_DEFAULT_PRECIS,
            ANTIALIASED_QUALITY,
            0,
            w!("Segoe UI"),
        );
        let old_font = SelectObject(memory, font.into());
        let mut area = RECT { right: widest as i32, ..Default::default() };
        DrawTextW(memory, &mut text, &mut area, DT_CALCRECT | DT_SINGLELINE | DT_NOPREFIX);
        let (width, height) = (area.right.clamp(1, widest.max(1) as i32), area.bottom.max(1));
        let mut out = Pixmap::new(width as u32, height as u32).expect("a size above zero");
        if let Some((picture, bytes)) = bitmap(width, height) {
            let old = SelectObject(memory, picture.into());
            SetBkMode(memory, TRANSPARENT);
            SetTextColor(memory, COLORREF(0x00ff_ffff));
            let mut area = RECT { left: 0, top: 0, right: width, bottom: height };
            DrawTextW(memory, &mut text, &mut area, DT_SINGLELINE | DT_NOPREFIX | DT_END_ELLIPSIS);
            let _ = GdiFlush();
            // White on black: how bright a pixel is says how much of it is covered.
            for (from, to) in bytes.chunks_exact(4).zip(out.data_mut().chunks_exact_mut(4)) {
                to.fill(from[1]);
            }
            SelectObject(memory, old);
            let _ = DeleteObject(picture.into());
        }
        SelectObject(memory, old_font);
        let _ = DeleteObject(font.into());
        let _ = DeleteDC(memory);
        out
    }
}
