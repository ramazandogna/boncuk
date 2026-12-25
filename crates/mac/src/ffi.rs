//! Small safe pieces around Apple's C and Objective-C interfaces.

use std::ffi::c_void;
use std::path::Path;
use std::ptr::{NonNull, null, null_mut};
use std::sync::mpsc;
use std::time::Duration;

use block2::{DynBlock, RcBlock};
use boncuk_core::wav::Format;
use objc2::rc::Retained;
use objc2::runtime::AnyObject;
use objc2_core_audio_types::{
    AudioStreamBasicDescription, kAudioFormatFlagIsFloat, kAudioFormatFlagIsPacked, kAudioFormatLinearPCM,
};
use objc2_core_foundation::CFRetained;
use objc2_core_media::*;
use objc2_core_video::CVImageBuffer;
use objc2_foundation::{NSDictionary, NSError, NSString, NSURL};

use crate::Result;

/// For Apple objects that are documented as usable from any thread, one at a time.
pub struct Shared<T>(pub T);
unsafe impl<T> Send for Shared<T> {}
unsafe impl<T> Sync for Shared<T> {}

pub fn text(error: &NSError) -> String {
    error.localizedDescription().to_string()
}

pub fn url(path: &Path) -> Retained<NSURL> {
    NSURL::fileURLWithPath(&NSString::from_str(&path.to_string_lossy()))
}

/// Runs something that answers through a completion handler and waits for it.
pub fn wait(start: impl FnOnce(&DynBlock<dyn Fn(*mut NSError)>)) -> Result<()> {
    wait_up_to(10, start)
}

/// For calls where macOS asks the person first.
pub fn wait_up_to(seconds: u64, start: impl FnOnce(&DynBlock<dyn Fn(*mut NSError)>)) -> Result<()> {
    let (tx, rx) = mpsc::channel();
    let done = RcBlock::new(move |error: *mut NSError| {
        let _ = tx.send(unsafe { error.as_ref() }.map(text));
    });
    start(&done);
    match rx.recv_timeout(Duration::from_secs(seconds)) {
        Ok(None) => Ok(()),
        Ok(Some(error)) => Err(error),
        Err(_) => Err("macOS did not answer".into()),
    }
}

pub fn settings(pairs: &[(&NSString, &AnyObject)]) -> Retained<NSDictionary<NSString, AnyObject>> {
    let (keys, values): (Vec<_>, Vec<_>) = pairs.iter().copied().unzip();
    NSDictionary::from_slices(&keys, &values)
}

/// Takes over a value that a `Create` function wrote.
unsafe fn created<T: objc2_core_foundation::Type>(status: i32, value: *const T, what: &str) -> Result<CFRetained<T>> {
    match NonNull::new(value.cast_mut()) {
        Some(value) if status == 0 => Ok(unsafe { CFRetained::from_raw(value) }),
        _ => Err(format!("{what} failed ({status})")),
    }
}

pub fn image_sample(image: &CVImageBuffer, time: CMTime) -> Result<CFRetained<CMSampleBuffer>> {
    unsafe {
        let mut format: *const CMVideoFormatDescription = null();
        let status = CMVideoFormatDescriptionCreateForImageBuffer(None, image, NonNull::from(&mut format));
        let format = created(status, format, "describing a frame")?;
        let mut timing =
            CMSampleTimingInfo { duration: kCMTimeInvalid, presentationTimeStamp: time, decodeTimeStamp: kCMTimeInvalid };
        let mut sample: *mut CMSampleBuffer = null_mut();
        let status = CMSampleBuffer::create_ready_with_image_buffer(
            None,
            image,
            &format,
            NonNull::from(&mut timing),
            NonNull::from(&mut sample),
        );
        created(status, sample, "preparing a frame")
    }
}

pub fn pcm_format(format: Format) -> Result<CFRetained<CMFormatDescription>> {
    let frame = format.channels as u32 * 4;
    let mut description = AudioStreamBasicDescription {
        mSampleRate: format.rate as f64,
        mFormatID: kAudioFormatLinearPCM,
        mFormatFlags: kAudioFormatFlagIsFloat | kAudioFormatFlagIsPacked,
        mBytesPerPacket: frame,
        mFramesPerPacket: 1,
        mBytesPerFrame: frame,
        mChannelsPerFrame: format.channels as u32,
        mBitsPerChannel: 32,
        mReserved: 0,
    };
    let mut out = null();
    unsafe {
        let status = CMAudioFormatDescriptionCreate(
            None,
            NonNull::from(&mut description),
            0,
            null(),
            0,
            null(),
            None,
            NonNull::from(&mut out),
        );
        created(status, out, "describing the sound")
    }
}

/// Interleaved samples that start at `frame`.
pub fn pcm_sample(
    samples: &[f32],
    description: &CMFormatDescription,
    format: Format,
    frame: u64,
) -> Result<CFRetained<CMSampleBuffer>> {
    let bytes = size_of_val(samples);
    let size = format.channels as usize * 4;
    unsafe {
        let mut block: *mut CMBlockBuffer = null_mut();
        let status = CMBlockBuffer::create_with_memory_block(
            None,
            null_mut(),
            bytes,
            None,
            null(),
            0,
            bytes,
            kCMBlockBufferAssureMemoryNowFlag,
            NonNull::from(&mut block),
        );
        let block = created(status, block, "preparing the sound")?;
        let source = NonNull::new(samples.as_ptr().cast_mut().cast::<c_void>()).expect("a slice has an address");
        if CMBlockBuffer::replace_data_bytes(source, &block, 0, bytes) != 0 {
            return Err("copying the sound failed".into());
        }
        let timing = CMSampleTimingInfo {
            duration: CMTime::new(1, format.rate as i32),
            presentationTimeStamp: CMTime::new(frame as i64, format.rate as i32),
            decodeTimeStamp: kCMTimeInvalid,
        };
        let mut sample: *mut CMSampleBuffer = null_mut();
        let status = CMSampleBuffer::create_ready(
            None,
            Some(&block),
            Some(description),
            (bytes / size) as isize,
            1,
            &timing,
            1,
            &size,
            NonNull::from(&mut sample),
        );
        created(status, sample, "preparing the sound")
    }
}

/// The samples of a captured sound buffer, interleaved.
pub fn pcm_of(sample: &CMSampleBuffer) -> Option<(Vec<f32>, Format)> {
    unsafe {
        let description = sample.format_description()?;
        let basic = CMAudioFormatDescriptionGetStreamBasicDescription(&description).as_ref()?;
        if basic.mBitsPerChannel != 32 || basic.mFormatFlags & kAudioFormatFlagIsFloat == 0 {
            return None;
        }
        let format = Format { rate: basic.mSampleRate as u32, channels: basic.mChannelsPerFrame as u16 };
        let block = sample.data_buffer()?;
        let mut raw = vec![0.0f32; block.data_length() / 4];
        let target = NonNull::new(raw.as_mut_ptr().cast::<c_void>())?;
        if CMBlockBuffer::copy_data_bytes(&block, 0, raw.len() * 4, target) != 0 {
            return None;
        }
        // One plane after another is how ScreenCaptureKit delivers stereo.
        const PLANAR: u32 = 1 << 5;
        if basic.mFormatFlags & PLANAR == 0 || format.channels < 2 {
            return Some((raw, format));
        }
        let frames = raw.len() / format.channels as usize;
        let interleaved =
            (0..frames).flat_map(|f| (0..format.channels as usize).map(move |c| (f, c))).map(|(f, c)| raw[c * frames + f]);
        Some((interleaved.collect(), format))
    }
}
