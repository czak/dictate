use std::sync::{Arc, Mutex};

use anyhow::{Context, Result};
use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use cpal::{BufferSize, Stream, StreamConfig};

use crate::log;

/// The only audio format the model accepts: mono, 16 kHz, f32 samples.
const CONFIG: StreamConfig = StreamConfig {
    channels: 1,
    sample_rate: 16_000,
    buffer_size: BufferSize::Default,
};

/// An in-progress recording. Dropping it without calling [`finish`] discards
/// the audio.
///
/// [`finish`]: Recording::finish
pub struct Recording {
    stream: Stream,
    samples: Arc<Mutex<Vec<f32>>>,
}

impl Recording {
    /// Starts recording mono 16 kHz f32 audio from the default input device.
    pub fn start() -> Result<Self> {
        let device = cpal::default_host()
            .default_input_device()
            .context("no default input device")?;

        let samples = Arc::new(Mutex::new(Vec::new()));
        let sink = Arc::clone(&samples);
        let stream = device.build_input_stream::<f32, _, _>(
            CONFIG,
            move |data: &[f32], _| sink.lock().unwrap().extend_from_slice(data),
            |err| log::err!("Stream error: {err}"),
            None,
        )?;
        stream.play()?;
        Ok(Self { stream, samples })
    }

    /// Stops recording and returns everything captured.
    pub fn finish(self) -> Vec<f32> {
        // Dropping the stream stops the callback, so nothing else holds the lock.
        drop(self.stream);
        std::mem::take(&mut *self.samples.lock().unwrap())
    }
}

/// Length in seconds of `samples` captured samples.
pub fn duration_secs(samples: usize) -> f64 {
    samples as f64 / f64::from(CONFIG.sample_rate)
}
