//! Still pictures through ImageIO, and the small ones shown in the library.

use std::path::Path;
use std::ptr::null_mut;

use boncuk_core::library::Media;
use objc2_av_foundation::AVAssetImageGenerator;
use objc2_core_foundation::*;
use objc2_core_graphics::*;
use objc2_core_media::CMTime;
use objc2_image_io::*;

use crate::Result;
use crate::ffi::{text, url};
use crate::media::asset;

type Image = CFRetained<CGImage>;

fn options(pairs: &[(&CFString, &CFType)]) -> CFRetained<CFDictionary<CFString, CFType>> {
    let (keys, values): (Vec<_>, Vec<_>) = pairs.iter().copied().unzip();
    CFDictionary::from_slices(&keys, &values)
}

/// The picture, turned the right way up. `longest` limits its longer side in pixels.
pub fn load(path: &Path, longest: Option<u32>) -> Result<Image> {
    let url = url(path);
    // NSURL and CFURL are the same object.
    let url: &CFURL = unsafe { &*(&raw const *url).cast() };
    let source = unsafe { CGImageSource::with_url(url, None) }.ok_or("the picture cannot be opened")?;
    from_source(&source, longest)
}

pub fn decode(data: &[u8]) -> Result<Image> {
    let source = unsafe { CGImageSource::with_data(&CFData::from_bytes(data), None) }.ok_or("the picture cannot be read")?;
    from_source(&source, None)
}

fn from_source(source: &CGImageSource, longest: Option<u32>) -> Result<Image> {
    unsafe {
        let yes = CFBoolean::new(true);
        let longest = CFNumber::new_i32(longest.unwrap_or(32_768) as i32);
        let options = options(&[
            (kCGImageSourceCreateThumbnailFromImageAlways, yes),
            (kCGImageSourceCreateThumbnailWithTransform, yes),
            (kCGImageSourceThumbnailMaxPixelSize, &longest),
        ]);
        source.thumbnail_at_index(0, Some(options.as_opaque())).ok_or("the picture cannot be read".into())
    }
}

pub fn size(path: &Path) -> Result<(u32, u32)> {
    let image = load(path, None)?;
    Ok((CGImage::width(Some(&image)) as u32, CGImage::height(Some(&image)) as u32))
}

pub fn encode(image: &CGImage, kind: &str, quality: f64) -> Result<Vec<u8>> {
    unsafe {
        let data = CFMutableData::new(None, 0).ok_or("no memory")?;
        let target =
            CGImageDestination::with_data(&data, &CFString::from_str(kind), 1, None).ok_or("macOS cannot write this format")?;
        let options = options(&[(kCGImageDestinationLossyCompressionQuality, &CFNumber::new_f64(quality))]);
        target.add_image(image, Some(options.as_opaque()));
        if !target.finalize() {
            return Err("the picture could not be written".into());
        }
        Ok(data.to_vec())
    }
}

/// Eight-bit brightness, row after row, with width and height.
pub fn brightness(image: &CGImage) -> (Vec<u8>, usize, usize) {
    let (width, height) = (CGImage::width(Some(image)), CGImage::height(Some(image)));
    let mut bytes = vec![0u8; width * height];
    unsafe {
        let gray = CGColorSpace::new_device_gray();
        let context = CGBitmapContextCreate(bytes.as_mut_ptr().cast(), width, height, 8, width, gray.as_deref(), 0);
        let whole = CGRect::new(CGPoint::new(0.0, 0.0), CGSize::new(width as f64, height as f64));
        CGContext::draw_image(context.as_deref(), whole, Some(image));
    }
    (bytes, width, height)
}

/// A small JPEG of a video or a picture. `longest` is for the longer side of a picture.
pub fn thumbnail(path: &Path, longest: u32) -> Result<Vec<u8>> {
    let image = match Media::of(path) {
        Some(Media::Picture) => load(path, Some(longest))?,
        Some(Media::Video) => frame(path)?,
        _ => return Err("this file has no picture".into()),
    };
    encode(&image, "public.jpeg", 0.7)
}

#[allow(deprecated)] // The new call answers later; this runs away from the main thread.
fn frame(path: &Path) -> Result<Image> {
    unsafe {
        let generator = AVAssetImageGenerator::assetImageGeneratorWithAsset(&asset(path));
        generator.setAppliesPreferredTrackTransform(true);
        generator.setMaximumSize(CGSize::new(192.0, 192.0));
        let image = generator.copyCGImageAtTime_actualTime_error(CMTime::new(1, 2), null_mut()).map_err(|e| text(&e))?;
        Ok(image.into())
    }
}
