//! Records the microphone into one raw file and reports the waveform as it grows.

use std::path::Path;
use std::sync::mpsc;
use std::thread::JoinHandle;

use boncuk_core::audio::Bars;
use boncuk_core::wav::Writer;

use crate::Result;
use crate::microphone::Microphone;

pub struct Voice {
    microphone: Option<Microphone>,
    disk: Option<JoinHandle<std::io::Result<u64>>>,
}

impl Voice {
    /// `on_bar` is called about twelve times a second, `on_error` at most once.
    pub fn start(
        path: &Path,
        device: Option<&str>,
        on_bar: impl FnMut(f32) + Send + 'static,
        on_error: impl Fn(String) + Send + Clone + 'static,
    ) -> Result<Self> {
        let (tx, rx) = mpsc::channel::<Vec<f32>>();
        let microphone = Microphone::open(
            device,
            move |samples, _, _| {
                let _ = tx.send(samples.to_vec());
            },
            on_error.clone(),
        )?;
        let format = microphone.format;
        let mut writer = Writer::create(path, format).map_err(|e| e.to_string())?;
        let mut on_bar = on_bar;
        let disk = std::thread::spawn(move || {
            let mut bars = Bars::new(format);
            // Ends when the microphone closes and the last samples are written.
            for samples in rx {
                if let Err(error) = writer.write(&samples) {
                    on_error(error.to_string());
                    return Err(error);
                }
                bars.add(&samples, &mut on_bar);
            }
            let frames = writer.finish()?;
            Ok(frames * 1_000_000 / format.rate as u64)
        });
        Ok(Self { microphone: Some(microphone), disk: Some(disk) })
    }

    /// Closes the microphone and returns the length in microseconds.
    pub fn stop(mut self) -> Result<u64> {
        self.microphone.take();
        let disk = self.disk.take().expect("stopped once");
        disk.join().map_err(|_| "the disk thread failed")?.map_err(|e| e.to_string())
    }
}
