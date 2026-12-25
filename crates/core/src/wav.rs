//! Raw sound on disk: 32-bit float WAV that can be read after a crash.
//!
//! The sizes in the header are refreshed about once a second. The reader trusts
//! the length of the file instead, so what was written before a crash is all there.

use std::fs::File;
use std::io::{self, BufWriter, Read, Seek, SeekFrom, Write};
use std::path::Path;

const HEADER: u64 = 44;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Format {
    pub rate: u32,
    pub channels: u16,
}

impl Format {
    fn frame_bytes(self) -> u64 {
        self.channels as u64 * 4
    }
}

pub struct Writer {
    file: BufWriter<File>,
    format: Format,
    frames: u64,
    saved: u64,
}

impl Writer {
    pub fn create(path: &Path, format: Format) -> io::Result<Self> {
        let mut writer = Self { file: BufWriter::new(File::create_new(path)?), format, frames: 0, saved: 0 };
        writer.header()?;
        Ok(writer)
    }

    /// Interleaved samples.
    pub fn write(&mut self, samples: &[f32]) -> io::Result<()> {
        for sample in samples {
            self.file.write_all(&sample.to_le_bytes())?;
        }
        self.frames += samples.len() as u64 / self.format.channels as u64;
        if self.frames - self.saved >= self.format.rate as u64 {
            self.header()?;
        }
        Ok(())
    }

    pub fn frames(&self) -> u64 {
        self.frames
    }

    pub fn finish(mut self) -> io::Result<u64> {
        self.header()?;
        self.file.get_ref().sync_all()?;
        Ok(self.frames)
    }

    fn header(&mut self) -> io::Result<()> {
        let Format { rate, channels } = self.format;
        let data = (self.frames * self.format.frame_bytes()).min((u32::MAX - 36) as u64) as u32;
        let mut h = Vec::with_capacity(HEADER as usize);
        h.extend(b"RIFF");
        h.extend((data + 36).to_le_bytes());
        h.extend(b"WAVEfmt ");
        h.extend(16u32.to_le_bytes());
        h.extend(3u16.to_le_bytes()); // IEEE float
        h.extend(channels.to_le_bytes());
        h.extend(rate.to_le_bytes());
        h.extend((rate * channels as u32 * 4).to_le_bytes());
        h.extend((channels * 4).to_le_bytes());
        h.extend(32u16.to_le_bytes());
        h.extend(b"data");
        h.extend(data.to_le_bytes());
        self.file.seek(SeekFrom::Start(0))?;
        self.file.write_all(&h)?;
        self.file.seek(SeekFrom::End(0))?;
        self.file.flush()?;
        self.saved = self.frames;
        Ok(())
    }
}

/// Reads files made by [`Writer`]. It is not a general WAV reader.
pub struct Reader {
    file: File,
    format: Format,
    frames: u64,
}

impl Reader {
    pub fn open(path: &Path) -> io::Result<Self> {
        let mut file = File::open(path)?;
        let mut h = [0; HEADER as usize];
        file.read_exact(&mut h)?;
        let format =
            Format { channels: u16::from_le_bytes([h[22], h[23]]), rate: u32::from_le_bytes([h[24], h[25], h[26], h[27]]) };
        if &h[0..4] != b"RIFF" || h[20] != 3 || &h[36..40] != b"data" || format.channels == 0 || format.rate == 0 {
            return Err(io::Error::new(io::ErrorKind::InvalidData, "not a Boncuk sound file"));
        }
        let frames = (file.metadata()?.len() - HEADER) / format.frame_bytes();
        Ok(Self { file, format, frames })
    }

    pub fn format(&self) -> Format {
        self.format
    }

    pub fn frames(&self) -> u64 {
        self.frames
    }

    /// Up to `count` frames from `start`, interleaved. Shorter at the end.
    pub fn read(&mut self, start: u64, count: usize) -> io::Result<Vec<f32>> {
        let count = (count as u64).min(self.frames.saturating_sub(start));
        let mut bytes = vec![0; (count * self.format.frame_bytes()) as usize];
        self.file.seek(SeekFrom::Start(HEADER + start * self.format.frame_bytes()))?;
        self.file.read_exact(&mut bytes)?;
        Ok(bytes.as_chunks::<4>().0.iter().map(|b| f32::from_le_bytes([b[0], b[1], b[2], b[3]])).collect())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn everything_flushed_is_read_after_a_crash() {
        let folder = tempfile::tempdir().unwrap();
        let path = folder.path().join("a.wav");
        let mut writer = Writer::create(&path, Format { rate: 100, channels: 2 }).unwrap();
        let samples: Vec<f32> = (0..500).map(|i| i as f32).collect();
        writer.write(&samples).unwrap();
        // No finish(): the process was killed. Half a sample is at the end.
        std::mem::forget(writer);
        std::fs::OpenOptions::new().append(true).open(&path).unwrap().write_all(&[1, 2, 3]).unwrap();

        let mut reader = Reader::open(&path).unwrap();
        assert_eq!(reader.format(), Format { rate: 100, channels: 2 });
        assert_eq!(reader.frames(), 250);
        assert_eq!(reader.read(249, 10).unwrap(), [498.0, 499.0]);
        assert!(reader.read(400, 10).unwrap().is_empty());
    }

    #[test]
    fn never_writes_over_a_recording() {
        let folder = tempfile::tempdir().unwrap();
        let path = folder.path().join("a.wav");
        let format = Format { rate: 48_000, channels: 1 };
        Writer::create(&path, format).unwrap().finish().unwrap();
        assert!(Writer::create(&path, format).is_err());
    }
}
