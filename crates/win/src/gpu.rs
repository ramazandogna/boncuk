//! The graphics chip, for capturing and for video.

use windows::Win32::Foundation::HMODULE;
use windows::Win32::Graphics::Direct3D::*;
use windows::Win32::Graphics::Direct3D11::*;
use windows::Win32::Media::MediaFoundation::{IMFDXGIDeviceManager, MFCreateDXGIDeviceManager};
use windows::core::Interface;

use crate::Result;
use crate::win::{Shared, text};

#[derive(Clone)]
pub struct Gpu {
    pub device: ID3D11Device,
    pub context: ID3D11DeviceContext,
    /// The chip can turn colours and sizes for video by itself.
    pub video: bool,
}

// SAFETY: a Direct3D device may be used from every thread, and its context is protected.
unsafe impl Send for Gpu {}
unsafe impl Sync for Gpu {}

impl Gpu {
    /// The chip, or the software that Windows has for computers without one.
    pub fn open() -> Result<Self> {
        Self::make(D3D_DRIVER_TYPE_HARDWARE, true)
            .or_else(|_| Self::make(D3D_DRIVER_TYPE_HARDWARE, false))
            .or_else(|_| Self::make(D3D_DRIVER_TYPE_WARP, false))
    }

    fn make(kind: D3D_DRIVER_TYPE, video: bool) -> Result<Self> {
        let mut flags = D3D11_CREATE_DEVICE_BGRA_SUPPORT;
        if video {
            flags |= D3D11_CREATE_DEVICE_VIDEO_SUPPORT;
        }
        let (mut device, mut context) = (None, None);
        unsafe {
            D3D11CreateDevice(
                None,
                kind,
                HMODULE::default(),
                flags,
                None,
                D3D11_SDK_VERSION,
                Some(&mut device),
                None,
                Some(&mut context),
            )
            .map_err(text)?;
            let (device, context) = (device.ok_or("no graphics")?, context.ok_or("no graphics")?);
            let locks: ID3D11Multithread = context.cast().map_err(text)?;
            let _ = locks.SetMultithreadProtected(true);
            let video = video && device.cast::<ID3D11VideoDevice>().is_ok();
            Ok(Self { device, context, video })
        }
    }

    /// What Media Foundation wants to share the chip with us.
    pub fn manager(&self) -> Result<Shared<IMFDXGIDeviceManager>> {
        let (mut token, mut manager) = (0, None);
        unsafe {
            MFCreateDXGIDeviceManager(&mut token, &mut manager).map_err(text)?;
            let manager = manager.ok_or("no graphics")?;
            manager.ResetDevice(&self.device, token).map_err(text)?;
            Ok(Shared(manager))
        }
    }
}
