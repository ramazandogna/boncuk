//! Still pictures through the imaging part of Windows, and the small ones shown in the
//! library.

use std::path::Path;

use boncuk_core::library::Media;
use windows::Win32::Foundation::GENERIC_READ;
use windows::Win32::Graphics::Imaging::*;
use windows::Win32::Media::MediaFoundation::MFVideoFormat_RGB32;
use windows::Win32::System::Com::StructuredStorage::{CreateStreamOnHGlobal, IPropertyBag2, PROPBAG2, PROPVARIANT};
use windows::Win32::System::Com::{CLSCTX_INPROC_SERVER, CoCreateInstance, IStream, STATFLAG_NONAME, STREAM_SEEK_SET};
use windows::Win32::System::Variant::VARIANT;
use windows::core::{GUID, Interface, PCWSTR, PWSTR, w};

use crate::media::{Movie, VIDEO, lines, rotation, size as size_of_movie};
use crate::paint::Pixmap;
use crate::win::{ready, text, wide_path};
use crate::Result;

/// Four bytes for a pixel: blue, green, red and how much is seen, already multiplied.
#[derive(Clone)]
pub struct Image {
    pub width: u32,
    pub height: u32,
    pub bytes: Vec<u8>,
}

impl Image {
    pub fn to_pixmap(&self) -> Option<Pixmap> {
        let mut out = Pixmap::new(self.width, self.height)?;
        crate::view::to_bgra(&self.bytes, out.data_mut());
        Some(out)
    }
}

fn factory() -> Result<IWICImagingFactory> {
    ready()?;
    unsafe { CoCreateInstance(&CLSID_WICImagingFactory, None, CLSCTX_INPROC_SERVER) }.map_err(text)
}

fn stream(bytes: &[u8]) -> Result<IStream> {
    unsafe {
        let stream = CreateStreamOnHGlobal(Default::default(), true).map_err(text)?;
        stream.Write(bytes.as_ptr().cast(), bytes.len() as u32, None).ok().map_err(text)?;
        stream.Seek(0, STREAM_SEEK_SET, None).map_err(text)?;
        Ok(stream)
    }
}

/// The picture, turned the right way up. `longest` limits its longer side in pixels.
pub fn load(path: &Path, longest: Option<u32>) -> Result<Image> {
    let factory = factory()?;
    let name = wide_path(path);
    let decoder = unsafe {
        factory.CreateDecoderFromFilename(PCWSTR(name.as_ptr()), None, GENERIC_READ, WICDecodeMetadataCacheOnDemand)
    };
    read(&factory, &decoder.map_err(|_| "the picture cannot be opened")?, longest)
}

pub fn decode(data: &[u8]) -> Result<Image> {
    let factory = factory()?;
    let stream = stream(data)?;
    let decoder = unsafe { factory.CreateDecoderFromStream(&stream, std::ptr::null(), WICDecodeMetadataCacheOnDemand) };
    read(&factory, &decoder.map_err(|_| "the picture cannot be read")?, None)
}

fn read(factory: &IWICImagingFactory, decoder: &IWICBitmapDecoder, longest: Option<u32>) -> Result<Image> {
    unsafe {
        let frame = decoder.GetFrame(0).map_err(text)?;
        let turn = turn_of(&frame);
        let (mut width, mut height) = (0, 0);
        frame.GetSize(&mut width, &mut height).map_err(text)?;
        let mut picture: IWICBitmapSource = frame.cast().map_err(text)?;
        let k = longest.map_or(1.0, |most| (most as f64 / width.max(height).max(1) as f64).min(1.0));
        if k < 1.0 {
            let side = |v: u32| ((v as f64 * k).round() as u32).max(1);
            let small = factory.CreateBitmapScaler().map_err(text)?;
            small.Initialize(&picture, side(width), side(height), WICBitmapInterpolationModeFant).map_err(text)?;
            picture = small.cast().map_err(text)?;
        }
        if turn != WICBitmapTransformRotate0 {
            // Turning asks for the lines again and again, so they are kept.
            let kept = factory.CreateBitmapFromSource(&picture, WICBitmapCacheOnLoad).map_err(text)?;
            let turned = factory.CreateBitmapFlipRotator().map_err(text)?;
            turned.Initialize(&kept, turn).map_err(text)?;
            picture = turned.cast().map_err(text)?;
        }
        let plain = WICConvertBitmapSource(&GUID_WICPixelFormat32bppPBGRA, &picture).map_err(text)?;
        plain.GetSize(&mut width, &mut height).map_err(text)?;
        let mut bytes = vec![0; width as usize * height as usize * 4];
        plain.CopyPixels(std::ptr::null(), width * 4, &mut bytes).map_err(text)?;
        Ok(Image { width, height, bytes })
    }
}

/// Cameras write down how they were held instead of turning the picture.
fn turn_of(frame: &IWICBitmapFrameDecode) -> WICBitmapTransformOptions {
    let held = unsafe {
        frame.GetMetadataQueryReader().ok().and_then(|about| {
            [w!("/app1/ifd/{ushort=274}"), w!("/ifd/{ushort=274}")].into_iter().find_map(|name| {
                let mut value = PROPVARIANT::default();
                about.GetMetadataByName(name, &mut value).ok()?;
                u16::try_from(&value).ok()
            })
        })
    };
    let (turn, flip) = (|t: WICBitmapTransformOptions| t, WICBitmapTransformFlipHorizontal);
    match held {
        Some(2) => flip,
        Some(3) => turn(WICBitmapTransformRotate180),
        Some(4) => WICBitmapTransformFlipVertical,
        Some(5) => WICBitmapTransformOptions(WICBitmapTransformRotate90.0 | flip.0),
        Some(6) => turn(WICBitmapTransformRotate90),
        Some(7) => WICBitmapTransformOptions(WICBitmapTransformRotate270.0 | flip.0),
        Some(8) => turn(WICBitmapTransformRotate270),
        _ => WICBitmapTransformRotate0,
    }
}

pub fn size(path: &Path) -> Result<(u32, u32)> {
    let image = load(path, None)?;
    Ok((image.width, image.height))
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Kind {
    Png,
    /// With a quality from 0 to 1. What is clear becomes white.
    Jpeg(f64),
}

pub fn encode(image: &Image, kind: Kind) -> Result<Vec<u8>> {
    let factory = factory()?;
    unsafe {
        let out = CreateStreamOnHGlobal(Default::default(), true).map_err(text)?;
        let container = if kind == Kind::Png { &GUID_ContainerFormatPng } else { &GUID_ContainerFormatJpeg };
        let encoder = factory.CreateEncoder(container, std::ptr::null()).map_err(text)?;
        encoder.Initialize(&out, WICBitmapEncoderNoCache).map_err(text)?;
        let (mut frame, mut options) = (None, None::<IPropertyBag2>);
        encoder.CreateNewFrame(&mut frame, &mut options).map_err(text)?;
        let frame = frame.ok_or("no picture")?;
        if let (Kind::Jpeg(quality), Some(options)) = (kind, &options) {
            let name = PROPBAG2 { pstrName: PWSTR(w!("ImageQuality").as_ptr().cast_mut()), ..Default::default() };
            options.Write(1, &name, &VARIANT::from(quality as f32)).map_err(text)?;
        }
        frame.Initialize(options.as_ref()).map_err(text)?;
        frame.SetSize(image.width, image.height).map_err(text)?;
        let (mut format, bytes): (GUID, Vec<u8>) = match kind {
            Kind::Png => (GUID_WICPixelFormat32bppBGRA, image.bytes.chunks_exact(4).flat_map(unmultiplied).collect()),
            Kind::Jpeg(_) => (GUID_WICPixelFormat24bppBGR, image.bytes.chunks_exact(4).flat_map(on_white).collect()),
        };
        frame.SetPixelFormat(&mut format).map_err(text)?;
        let line = bytes.len() as u32 / image.height.max(1);
        frame.WritePixels(image.height, line, &bytes).map_err(text)?;
        frame.Commit().map_err(text)?;
        encoder.Commit().map_err(text)?;
        let mut about = Default::default();
        out.Stat(&mut about, STATFLAG_NONAME).map_err(text)?;
        out.Seek(0, STREAM_SEEK_SET, None).map_err(text)?;
        let mut data = vec![0; about.cbSize as usize];
        out.Read(data.as_mut_ptr().cast(), data.len() as u32, None).ok().map_err(text)?;
        Ok(data)
    }
}

fn unmultiplied(p: &[u8]) -> [u8; 4] {
    let back = |v: u8| if p[3] == 0 { 0 } else { (v as u32 * 255 / p[3] as u32).min(255) as u8 };
    [back(p[0]), back(p[1]), back(p[2]), p[3]]
}

fn on_white(p: &[u8]) -> [u8; 3] {
    let rest = 255 - p[3];
    [p[0].saturating_add(rest), p[1].saturating_add(rest), p[2].saturating_add(rest)]
}

/// Eight-bit brightness, row after row.
pub fn brightness(image: &Image) -> Vec<u8> {
    let light = |p: &[u8]| ((p[0] as u32 * 18 + p[1] as u32 * 183 + p[2] as u32 * 55) >> 8) as u8;
    image.bytes.chunks_exact(4).map(|p| light(&on_white(p))).collect()
}

/// A small JPEG of a video or a picture. `longest` is for the longer side of a picture.
pub fn thumbnail(path: &Path, longest: u32) -> Result<Vec<u8>> {
    let image = match Media::of(path) {
        Some(Media::Picture) => load(path, Some(longest))?,
        Some(Media::Video) => frame(path)?,
        _ => return Err("this file has no picture".into()),
    };
    encode(&image, Kind::Jpeg(0.7))
}

/// A picture from the start of a video, for a list.
fn frame(path: &Path) -> Result<Image> {
    let movie = Movie::open(path, VIDEO, None)?;
    let kind = movie.stored()?;
    let (width, height) = size_of_movie(&kind)?;
    let k = (192.0 / width.max(height).max(1) as f64).min(1.0);
    let even = |v: u32| ((v as f64 * k / 2.0).round() as u32 * 2).max(2);
    let (width, height) = (even(width), even(height));
    movie.unpack_picture(MFVideoFormat_RGB32, width, height)?;
    if movie.seconds() > 1.0 {
        movie.seek(0.5)?;
    }
    let (_, sample) = movie.next()?.ok_or("the file has no picture")?;
    let mut bytes = Vec::with_capacity((width * height * 4) as usize);
    lines(&sample, width as usize * 4, height as usize, |line| bytes.extend(line))?;
    bytes.iter_mut().skip(3).step_by(4).for_each(|a| *a = 255);
    Ok(turned(Image { width, height, bytes }, rotation(&kind)))
}

/// Turned against the clock by so many degrees, as videos of telephones ask for.
fn turned(image: Image, degrees: u32) -> Image {
    let (w, h) = (image.width as usize, image.height as usize);
    let (width, height) = if degrees % 180 == 90 { (h, w) } else { (w, h) };
    let mut bytes = Vec::with_capacity(image.bytes.len());
    for y in 0..height {
        for x in 0..width {
            let (from_x, from_y) = match degrees {
                90 => (w - 1 - y, x),
                180 => (w - 1 - x, h - 1 - y),
                270 => (y, h - 1 - x),
                _ => (x, y),
            };
            let at = (from_y * w + from_x) * 4;
            bytes.extend(&image.bytes[at..at + 4]);
        }
    }
    Image { width: width as u32, height: height as u32, bytes }
}
