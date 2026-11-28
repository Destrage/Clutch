//! Soundboard audio. Pads the stream hears play through the "Soundboard" mixer source (one per
//! setup, with its own knob, mute and track routing); pads the streamer hears play on the
//! monitoring device through [`crate::sounds::SoundPlayer`]. Both mix the same keyed voices.

use estream_audio::{AudioSource, BLOCK, Block};
use estream_core::Timestamp;
use estream_engine::{PropertySchema, SourceType};
use std::sync::mpsc::{Receiver, Sender, channel};
use std::sync::{Arc, Mutex};

pub const KIND: &str = "soundboard";

/// Most voices that play at once (the oldest gives way).
const MAX_VOICES: usize = 32;

/// A command for the voices of one output.
#[derive(Clone, Debug)]
pub enum PadCommand {
    /// Plays decoded 48 kHz interleaved stereo `samples` from frame `start` to `end` (clamped
    /// to the sound), at `volume`, under `key`, over anything already playing.
    Play {
        key: u128,
        samples: Arc<Vec<f32>>,
        start: usize,
        end: usize,
        volume: f32,
    },
    /// Stops every voice with `key`.
    Stop(u128),
    StopAll,
}

struct Voice {
    key: u128,
    samples: Arc<Vec<f32>>,
    frame: usize,
    end: usize,
    volume: f32,
}

/// Voices being played, keyed by pad (key 0: unkeyed sounds such as stream event sounds).
pub struct Voices {
    list: Vec<Voice>,
}

impl Default for Voices {
    fn default() -> Self {
        Self {
            list: Vec::with_capacity(MAX_VOICES),
        }
    }
}

impl Voices {
    pub fn is_empty(&self) -> bool {
        self.list.is_empty()
    }

    pub fn apply(&mut self, command: PadCommand) {
        match command {
            PadCommand::Play {
                key,
                samples,
                start,
                end,
                volume,
            } => {
                let frames = samples.len() / 2;
                let end = if end == 0 { frames } else { end.min(frames) };
                if start >= end {
                    return;
                }
                if self.list.len() >= MAX_VOICES {
                    self.list.remove(0);
                }
                self.list.push(Voice {
                    key,
                    samples,
                    frame: start,
                    end,
                    volume: volume.clamp(0.0, 1.0),
                });
            }
            PadCommand::Stop(key) => self.list.retain(|v| v.key != key),
            PadCommand::StopAll => self.list.clear(),
        }
    }

    /// Adds the next block of every voice to `block` and drops finished ones. Returns whether
    /// anything played.
    pub fn mix_into(&mut self, block: &mut Block) -> bool {
        let any = !self.list.is_empty();
        for v in &mut self.list {
            let n = (v.end - v.frame).min(BLOCK);
            let s = &v.samples[v.frame * 2..(v.frame + n) * 2];
            for (i, [l, r]) in s.as_chunks::<2>().0.iter().enumerate() {
                block.l[i] += l * v.volume;
                block.r[i] += r * v.volume;
            }
            v.frame += n;
        }
        self.list.retain(|v| v.frame < v.end);
        any
    }
}

/// The running Soundboard source's commands (the newest source wins: one per setup).
static FEED: Mutex<Option<Sender<PadCommand>>> = Mutex::new(None);

/// Sends a command to the Soundboard mixer source. False when there is none running.
pub fn send(command: PadCommand) -> bool {
    FEED.lock()
        .ok()
        .and_then(|f| f.as_ref().map(|tx| tx.send(command).is_ok()))
        .unwrap_or(false)
}

struct SoundboardSource {
    rx: Receiver<PadCommand>,
    voices: Voices,
}

impl AudioSource for SoundboardSource {
    fn update(&mut self, _: &serde_json::Value) -> Result<(), String> {
        Ok(())
    }

    fn read(&mut self, block: &mut Block, _: Timestamp) -> usize {
        while let Ok(c) = self.rx.try_recv() {
            self.voices.apply(c);
        }
        block.clear();
        if self.voices.mix_into(block) {
            for s in block.l.iter_mut().chain(block.r.iter_mut()) {
                *s = s.clamp(-1.0, 1.0);
            }
            BLOCK
        } else {
            0
        }
    }
}

/// The Soundboard mixer source (added by the app when a pad plays to the stream; not offered
/// in Add source).
pub fn source_type() -> SourceType {
    SourceType::audio(
        KIND,
        "Soundboard",
        "Soundboard pads the stream hears",
        |_| PropertySchema::new(vec![]),
        |_| {
            let (tx, rx) = channel();
            if let Ok(mut f) = FEED.lock() {
                *f = Some(tx);
            }
            Ok(Box::new(SoundboardSource {
                rx,
                voices: Voices::default(),
            }) as Box<dyn AudioSource>)
        },
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn play(key: u128, frames: usize, value: f32, start: usize, end: usize) -> PadCommand {
        PadCommand::Play {
            key,
            samples: Arc::new(vec![value; frames * 2]),
            start,
            end,
            volume: 1.0,
        }
    }

    #[test]
    fn trims_layers_and_stops_by_key() {
        let mut v = Voices::default();
        // Trimmed to 100..100 + BLOCK + 50: one full block, then 50 frames.
        v.apply(play(1, BLOCK * 4, 0.25, 100, 100 + BLOCK + 50));
        v.apply(play(2, BLOCK * 3, 0.5, 0, 0));
        let mut b = Block::default();
        assert!(v.mix_into(&mut b));
        assert!((b.l[0] - 0.75).abs() < 1e-6);
        b.clear();
        v.mix_into(&mut b);
        assert!((b.l[49] - 0.75).abs() < 1e-6);
        assert!((b.l[50] - 0.5).abs() < 1e-6, "pad 1 ended at its trim");
        v.apply(PadCommand::Stop(2));
        assert!(v.is_empty());
        b.clear();
        assert!(!v.mix_into(&mut b));
        assert_eq!(b.l[0], 0.0);
    }

    #[test]
    fn empty_trims_are_ignored_and_stop_all_clears() {
        let mut v = Voices::default();
        v.apply(play(1, 100, 1.0, 100, 0));
        assert!(v.is_empty(), "starts at the end");
        for k in 0..40 {
            v.apply(play(k, 1000, 0.1, 0, 0));
        }
        assert_eq!(v.list.len(), MAX_VOICES);
        v.apply(PadCommand::StopAll);
        assert!(v.is_empty());
    }

    #[test]
    fn the_source_plays_what_is_sent() {
        let mut registry = estream_engine::SourceRegistry::default();
        registry.register(source_type());
        let mut src = registry
            .create_audio(KIND, &serde_json::json!({}))
            .unwrap()
            .unwrap();
        let mut b = Block::default();
        assert_eq!(src.read(&mut b, Timestamp::ZERO), 0);
        assert!(send(play(7, BLOCK, 2.0, 0, 0)));
        assert_eq!(src.read(&mut b, Timestamp::ZERO), BLOCK);
        assert_eq!(b.r[3], 1.0, "clamped");
    }
}
