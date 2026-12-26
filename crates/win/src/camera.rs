//! The camera, picture by picture, on a thread of its own.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

use windows::Win32::Media::MediaFoundation::*;
use windows::Win32::System::Com::CoTaskMemFree;

use crate::Result;
use crate::media::{Movie, VIDEO, attributes, frame_rate, lines, size};
use crate::paint::Pixmap;
use crate::win::{Shared, ready, text};

/// Dropping it lets go of the camera, and its light goes out.
pub struct Camera {
    newest: Arc<Mutex<Option<Pixmap>>>,
    gone: Arc<AtomicBool>,
}

impl Camera {
    /// Opening takes a moment and must not hold up the panel, so only a missing camera is
    /// told at once. `tell` is called for every picture, on the other thread.
    pub fn open(tell: impl Fn() + Send + 'static) -> Result<Self> {
        let device = Shared(find()?);
        let (newest, gone) = (Arc::new(Mutex::new(None)), Arc::new(AtomicBool::new(false)));
        let camera = Self { newest: newest.clone(), gone: gone.clone() };
        std::thread::spawn(move || {
            let device = device;
            if let Err(error) = watch(&device.0, &newest, &gone, &tell) {
                eprintln!("the camera stopped: {error}");
            }
            let _ = unsafe { device.0.ShutdownObject() };
        });
        Ok(camera)
    }

    /// A picture that was not taken yet.
    pub fn take(&self) -> Option<Pixmap> {
        self.newest.lock().unwrap().take()
    }
}

impl Drop for Camera {
    fn drop(&mut self) {
        self.gone.store(true, Ordering::Relaxed);
    }
}

fn find() -> Result<IMFActivate> {
    ready()?;
    let wanted = attributes(1)?;
    unsafe {
        let video = &MF_DEVSOURCE_ATTRIBUTE_SOURCE_TYPE_VIDCAP_GUID;
        wanted.SetGUID(&MF_DEVSOURCE_ATTRIBUTE_SOURCE_TYPE, video).map_err(text)?;
        let (mut list, mut count) = (std::ptr::null_mut(), 0);
        MFEnumDeviceSources(&wanted, &mut list, &mut count).map_err(text)?;
        let mut first = None;
        for i in 0..count as usize {
            // Every entry is ours to let go.
            let one = std::ptr::read(list.add(i));
            first = first.or(one);
        }
        CoTaskMemFree(Some(list as *const _));
        first.ok_or("no camera".into())
    }
}

fn watch(device: &IMFActivate, newest: &Mutex<Option<Pixmap>>, gone: &AtomicBool, tell: &impl Fn()) -> Result<()> {
    ready()?;
    let source: IMFMediaSource = unsafe { device.ActivateObject() }.map_err(text)?;
    let movie = Movie::of_source(&source)?;
    // The largest picture that is not more than the small window needs.
    let mut best: Option<(u64, IMFMediaType)> = None;
    for i in 0.. {
        let Ok(kind) = (unsafe { movie.reader.0.GetNativeMediaType(VIDEO, i) }) else { break };
        let (width, height) = size(&kind)?;
        let fits = height <= 720 && frame_rate(&kind) >= 20.0;
        let worth = width as u64 * height as u64 + if fits { 1 << 40 } else { 0 };
        if best.as_ref().is_none_or(|(old, _)| worth > *old) {
            best = Some((worth, kind));
        }
    }
    let (_, kind) = best.ok_or("the camera has no picture")?;
    movie.unpack(&kind)?;
    let (width, height) = size(&kind)?;
    movie.unpack_picture(MFVideoFormat_RGB32, width, height)?;
    while !gone.load(Ordering::Relaxed) {
        let Some((_, sample)) = movie.next()? else { break };
        let mut picture = Pixmap::new(width, height).ok_or("no picture")?;
        let line = width as usize * 4;
        let mut out = picture.data_mut().chunks_exact_mut(line);
        lines(&sample, line, height as usize, |from| {
            // Mirrored, as people know themselves.
            for (a, b) in from.chunks_exact(4).rev().zip(out.next().into_iter().flat_map(|l| l.chunks_exact_mut(4))) {
                b.copy_from_slice(&[a[2], a[1], a[0], 255]);
            }
        })?;
        *newest.lock().unwrap() = Some(picture);
        tell();
    }
    let _ = unsafe { source.Shutdown() };
    Ok(())
}
