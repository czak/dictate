//! The server's state and what it does for each [`Request`]: record from the
//! microphone, then transcribe the recording and type the text.

use std::path::Path;
use std::time::Instant;

use anyhow::{Context, Result, anyhow, bail};
use transcribe_cpp::{Model, RunOptions, Session, TranscriptStyle, disable_logging};

use crate::capture::{self, Recording};
use crate::indicator::RecordingIndicator;
use crate::keyboard::Typist;
use crate::log;
use crate::socket::Request;
use crate::wayland::Wayland;

/// The XKB layout the virtual keyboard types with. Fixed for now.
const LAYOUT: &str = "pl";

pub struct Dictation {
    session: Session,
    keyboard: Typist,
    /// `None` if the compositor cannot show one; dictation works without it.
    indicator: Option<RecordingIndicator>,
    /// The capture in progress, if any.
    recording: Option<Recording>,
}

impl Dictation {
    /// Connects the virtual keyboard and the recording indicator, then loads
    /// the model.
    pub fn new(model_path: &Path) -> Result<Self> {
        // The native library and ggml log to stderr by default. Silence them so
        // the output is only our own events. Must happen before the model loads.
        disable_logging();

        let wayland = Wayland::connect()?;
        let keyboard = Typist::new(&wayland, LAYOUT)?;
        let indicator = RecordingIndicator::new(&wayland)
            .inspect_err(|err| log::warning!("No recording indicator: {err:#}"))
            .ok();

        let started = Instant::now();
        let model = Model::load(model_path)?;
        let session = model.session()?;
        log::info!(
            "Loaded {} in {:.2}s",
            model_path.display(),
            started.elapsed().as_secs_f64()
        );
        match model.device() {
            Ok(device) => log::info!("Running on {} ({})", model.backend(), device.description),
            Err(_) => log::info!("Running on {}", model.backend()),
        }
        let languages = model.capabilities()?.languages;
        if !languages.is_empty() {
            log::info!("Supported languages: {}", languages.join(", "));
        }

        Ok(Self {
            session,
            keyboard,
            indicator,
            recording: None,
        })
    }

    pub fn handle(&mut self, request: Request) -> Result<()> {
        match request {
            Request::Record => self.record(),
            Request::Transcribe { language } => self.transcribe(language.as_deref()),
        }
    }

    /// Starts a capture and shows the recording indicator. Fails if one is
    /// already running.
    fn record(&mut self) -> Result<()> {
        if self.recording.is_some() {
            bail!("already recording");
        }
        let recording =
            Recording::start().context("cannot record from the default input device")?;
        self.recording = Some(recording);
        log::info!("Recording started");

        if let Some(indicator) = &mut self.indicator
            && let Err(err) = indicator.show()
        {
            log::warning!("Cannot show recording indicator: {err:#}");
        }
        Ok(())
    }

    /// Ends the capture, transcribes it, and types the text. Fails if nothing
    /// is recording.
    fn transcribe(&mut self, language: Option<&str>) -> Result<()> {
        let recording = self.recording.take().context("not recording")?;
        if let Some(indicator) = &mut self.indicator
            && let Err(err) = indicator.hide()
        {
            log::warning!("Cannot hide recording indicator: {err:#}");
        }
        let samples = recording.finish();
        log::info!(
            "Recording stopped. {:.2}s captured",
            capture::duration_secs(samples.len())
        );

        let text = self.run_model(&samples, language)?;
        // Keep the transcript in the error so it is not lost if typing fails.
        let skipped = self
            .keyboard
            .type_text(&text)
            .map_err(|err| anyhow!("cannot type transcript ({err:#}): {text}"))?;
        if !skipped.is_empty() {
            log::warning!(
                "Skipped {} characters that have no key: {skipped:?} in {text:?}",
                skipped.chars().count()
            );
        }
        Ok(())
    }

    fn run_model(&mut self, samples: &[f32], language: Option<&str>) -> Result<String> {
        let options = RunOptions {
            language: language.map(Into::into),
            // Drop fillers, repetitions and false starts. Models without the
            // feature ignore it.
            transcript_style: TranscriptStyle::Clean,
            ..RunOptions::default()
        };
        let started = Instant::now();
        let transcript = self.session.run(samples, &options)?;
        let elapsed_secs = started.elapsed().as_secs_f64();
        log::info!(
            "Transcribed in {elapsed_secs:.2}s ({:.0}x realtime)",
            capture::duration_secs(samples.len()) / elapsed_secs
        );
        Ok(transcript.text.trim().to_string())
    }
}
