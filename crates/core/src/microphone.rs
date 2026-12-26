//! Any microphone the computer knows, through cpal.

use std::str::FromStr;

use crate::wav::Format;
use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use serde::Serialize;

use crate::Result;

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Device {
    pub id: String,
    pub name: String,
}

pub fn devices() -> Vec<Device> {
    let Ok(devices) = cpal::default_host().input_devices() else { return Vec::new() };
    devices.filter_map(|d| describe(&d)).collect()
}

/// The chosen microphone, or the system's own choice when it is not connected.
pub fn current(id: Option<&str>) -> Option<Device> {
    find(id).as_ref().and_then(describe)
}

fn describe(device: &cpal::Device) -> Option<Device> {
    Some(Device { id: device.id().ok()?.to_string(), name: device.description().ok()?.name().to_string() })
}

fn find(id: Option<&str>) -> Option<cpal::Device> {
    let host = cpal::default_host();
    id.and_then(|id| host.device_by_id(&cpal::DeviceId::from_str(id).ok()?)).or_else(|| host.default_input_device())
}

/// An open microphone. Dropping it closes the microphone.
pub struct Microphone {
    _stream: cpal::Stream,
    pub format: Format,
}

impl Microphone {
    /// `on_sound` gets interleaved samples and the time of the first one, in
    /// seconds on the host clock. It runs on the sound thread and must not wait.
    pub fn open(
        id: Option<&str>,
        mut on_sound: impl FnMut(&[f32], Format, f64) + Send + 'static,
        on_error: impl Fn(String) + Send + 'static,
    ) -> Result<Self> {
        let device = find(id).ok_or("no microphone")?;
        let config = device.default_input_config().map_err(|e| e.to_string())?;
        if config.sample_format() != cpal::SampleFormat::F32 {
            return Err(format!("the microphone gives {} samples", config.sample_format()));
        }
        let format = Format { rate: config.sample_rate(), channels: config.channels() };
        let stream = device
            .build_input_stream(
                config.into(),
                move |samples: &[f32], info: &cpal::InputCallbackInfo| {
                    on_sound(samples, format, info.timestamp().capture.as_nanos() as f64 / 1e9);
                },
                move |error| on_error(error.to_string()),
                None,
            )
            .map_err(|e| e.to_string())?;
        stream.play().map_err(|e| e.to_string())?;
        Ok(Self { _stream: stream, format })
    }
}
