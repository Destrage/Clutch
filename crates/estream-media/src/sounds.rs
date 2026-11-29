//! Short sounds for the streamer (stream event sounds, soundboard pads only the streamer
//! hears): decoded once with FFmpeg, mixed on a small thread and played on an output device
//! (the monitoring device), never into the mix.

use crate::audio_file::decode_stereo;
use crate::soundboard::{PadCommand, Voices};
use estream_audio::devices::MonitorOutput;
use estream_audio::mixer::MonitorSink;
use estream_audio::{BLOCK, Block, SAMPLE_RATE};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::mpsc::{Receiver, RecvTimeoutError, Sender, channel};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

const BLOCK_TIME: Duration = Duration::from_micros(BLOCK as u64 * 1_000_000 / SAMPLE_RATE as u64);

enum Command {
    Play(PathBuf, f32),
    Pad(PadCommand),
    Stop,
}

/// Plays short sound files on one output device. Dropping it stops playback.
pub struct SoundPlayer {
    device: String,
    tx: Sender<Command>,
    thread: Option<JoinHandle<()>>,
}

impl SoundPlayer {
    /// Starts a player on `device` (empty for the default output).
    pub fn start(device: &str) -> Self {
        let (tx, rx) = channel();
        let id = device.to_owned();
        let thread = std::thread::Builder::new()
            .name("estream-sounds".into())
            .spawn(move || run(MonitorOutput::start(&id), &rx))
            .ok();
        Self {
            device: device.to_owned(),
            tx,
            thread,
        }
    }

    /// The device it plays on.
    pub fn device(&self) -> &str {
        &self.device
    }

    /// Plays `path` once at `volume` (0..1), over anything already playing.
    pub fn play(&self, path: &Path, volume: f32) {
        let _ = self
            .tx
            .send(Command::Play(path.to_path_buf(), volume.clamp(0.0, 1.0)));
    }

    /// Plays or stops soundboard pads (already decoded).
    pub fn pad(&self, command: PadCommand) {
        let _ = self.tx.send(Command::Pad(command));
    }
}

impl Drop for SoundPlayer {
    fn drop(&mut self) {
        let _ = self.tx.send(Command::Stop);
        if let Some(t) = self.thread.take() {
            let _ = t.join();
        }
    }
}

/// Decoded sounds by file (`None`: couldn't be decoded, reported once).
#[derive(Default)]
struct Cache(HashMap<PathBuf, Option<Arc<Vec<f32>>>>);

impl Cache {
    fn get(&mut self, path: &Path) -> Option<Arc<Vec<f32>>> {
        self.0
            .entry(path.to_path_buf())
            .or_insert_with(|| match decode_stereo(path) {
                Ok(s) => Some(Arc::new(s)),
                Err(e) => {
                    tracing::warn!(path = %path.display(), error = %e, "sound couldn't be played");
                    None
                }
            })
            .clone()
    }
}

fn run(mut out: impl MonitorSink, rx: &Receiver<Command>) {
    let mut cache = Cache::default();
    let mut voices = Voices::default();
    let mut block = Block::default();
    let mut next = Instant::now();
    loop {
        // Idle: wait for a sound; playing: take commands without waiting.
        let command = if voices.is_empty() {
            match rx.recv_timeout(Duration::from_millis(250)) {
                Ok(c) => Some(c),
                Err(RecvTimeoutError::Timeout) => None,
                Err(RecvTimeoutError::Disconnected) => return,
            }
        } else {
            rx.try_recv().ok()
        };
        let idle = voices.is_empty();
        match command {
            Some(Command::Stop) => return,
            Some(Command::Play(path, volume)) => {
                if let Some(samples) = cache.get(&path) {
                    voices.apply(PadCommand::Play {
                        key: 0,
                        samples,
                        start: 0,
                        end: 0,
                        volume,
                    });
                }
            }
            Some(Command::Pad(c)) => voices.apply(c),
            None => {}
        }
        // The clock (re)starts with the first sound after silence.
        if idle && !voices.is_empty() {
            next = Instant::now();
        }
        if voices.is_empty() {
            continue;
        }
        block.clear();
        voices.mix_into(&mut block);
        for s in block.l.iter_mut().chain(block.r.iter_mut()) {
            *s = s.clamp(-1.0, 1.0);
        }
        out.push(&block);
        next += BLOCK_TIME;
        if let Some(wait) = next.checked_duration_since(Instant::now()) {
            std::thread::sleep(wait);
        }
    }
}
