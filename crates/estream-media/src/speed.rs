//! How fast this PC's hardware encoders are: a short test that encodes generated 1080p frames at
//! each preset, in one session and then in two at once. GPUs with several encoder engines run
//! two sessions faster in total than one; a single H.264 session never uses more than one engine.
//! Measuring covers every GPU, where a table of models would miss laptop and new ones.

use crate::MediaError;
use crate::encode::{self, VideoEncoder};
use crate::settings::{Preset, RateControl, RecordingSettings, VideoCodec};
use estream_core::{Rational, Timestamp};
use estream_engine::VideoFrame;
use serde::{Deserialize, Serialize};
use std::sync::Barrier;
use std::time::{Duration, Instant};

/// The size the test encodes; speeds are in frames of this size.
pub const WIDTH: u32 = 1920;
pub const HEIGHT: u32 = 1080;
const PRESETS: [Preset; 3] = [Preset::Performance, Preset::Balanced, Preset::Quality];
/// How long each measurement runs, after a short warm-up.
const MEASURE: Duration = Duration::from_millis(500);
const WARM_UP: Duration = Duration::from_millis(100);

/// One encoder's measured speed at one preset, in 1080p frames a second.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct EncoderSpeed {
    /// FFmpeg's encoder name, e.g. `h264_nvenc`.
    pub encoder: String,
    pub preset: Preset,
    /// One session alone.
    pub single: u32,
    /// Two sessions at once, added up.
    pub pair: u32,
}

impl EncoderSpeed {
    /// What all sessions together manage. Two sessions measuring a little below one is noise.
    pub fn total(&self) -> u32 {
        self.single.max(self.pair)
    }

    /// One line for the measuring process's output.
    fn line(&self) -> String {
        let preset = PRESETS.iter().position(|p| *p == self.preset).unwrap_or(0);
        format!(
            "speed {} {preset} {} {}",
            self.encoder, self.single, self.pair
        )
    }

    /// Reads [`Self::line`]; anything else (driver chatter) is `None`.
    pub fn parse(line: &str) -> Option<Self> {
        let mut parts = line.split_whitespace();
        if parts.next()? != "speed" {
            return None;
        }
        let encoder = parts.next().filter(|n| encode::label(n).is_some())?;
        let preset = *PRESETS.get(parts.next()?.parse::<usize>().ok()?)?;
        let single = parts.next()?.parse().ok().filter(|f| *f > 0)?;
        let pair = parts.next()?.parse().ok()?;
        Some(Self {
            encoder: encoder.to_owned(),
            preset,
            single,
            pair,
        })
    }
}

/// Measures each hardware H.264 encoder in `encoders` and prints a line per preset. Runs in a
/// child process, so a driver that crashes takes only that down.
pub fn measure_and_print(encoders: &[String]) {
    for name in encoders {
        let h264 = encode::codec(name) == Some(VideoCodec::H264) && encode::is_hardware(name);
        if !h264 {
            continue;
        }
        for preset in PRESETS {
            if let Ok(speed) = measure(name, preset) {
                println!("{}", speed.line());
            }
        }
    }
}

/// Measures one encoder at one preset.
pub fn measure(name: &str, preset: Preset) -> Result<EncoderSpeed, MediaError> {
    crate::init();
    let frames = test_frames();
    let single = run(name, preset, &frames, 1)?;
    // A driver that refuses a second session still has a usable single figure.
    let pair = run(name, preset, &frames, 2).unwrap_or(0.0);
    Ok(EncoderSpeed {
        encoder: name.to_owned(),
        preset,
        single: single.round() as u32,
        pair: pair.round() as u32,
    })
}

/// Encodes in `sessions` threads at once: frames a second, added up.
fn run(
    name: &str,
    preset: Preset,
    frames: &[VideoFrame],
    sessions: usize,
) -> Result<f64, MediaError> {
    let settings = RecordingSettings {
        rate_control: RateControl::Cbr,
        bitrate_kbps: 6_000,
        preset,
        ..Default::default()
    };
    let mut encoders = (0..sessions)
        .map(|_| VideoEncoder::open(name, WIDTH, HEIGHT, Rational::fps(60), &settings))
        .collect::<Result<Vec<_>, _>>()?;
    let start = Barrier::new(sessions);
    let rates: Vec<Result<f64, MediaError>> = std::thread::scope(|s| {
        let threads: Vec<_> = encoders
            .iter_mut()
            .map(|enc| s.spawn(|| encode_for(enc, frames, &start)))
            .collect();
        threads
            .into_iter()
            .map(|t| {
                t.join()
                    .unwrap_or_else(|_| Err(MediaError::Engine("the speed test stopped".into())))
            })
            .collect()
    });
    rates.into_iter().sum()
}

fn encode_for(
    enc: &mut VideoEncoder,
    frames: &[VideoFrame],
    start: &Barrier,
) -> Result<f64, MediaError> {
    start.wait();
    let mut pts = 0i64;
    let mut encode_until = |length: Duration| -> Result<(u64, f64), MediaError> {
        let (began, mut done) = (Instant::now(), 0u64);
        while began.elapsed() < length {
            // Packets finished, not frames sent: the encoder queues a few.
            let frame = &frames[pts as usize % frames.len()];
            enc.encode(frame, pts, false, &mut |_| done += 1)?;
            pts += 1;
        }
        Ok((done, began.elapsed().as_secs_f64()))
    };
    encode_until(WARM_UP)?;
    let (done, seconds) = encode_until(MEASURE)?;
    Ok(done as f64 / seconds)
}

/// A few frames of moving detail, made up front so making them isn't measured.
fn test_frames() -> Vec<VideoFrame> {
    let (w, h) = (WIDTH as usize, HEIGHT as usize);
    (0..8usize)
        .map(|n| {
            let mut data = vec![128u8; w * h * 3 / 2];
            for (y, row) in data[..w * h].chunks_exact_mut(w).enumerate() {
                for (x, p) in row.iter_mut().enumerate() {
                    let moved = x + n * 8;
                    let texture = (moved.wrapping_mul(31) ^ y.wrapping_mul(17)) & 31;
                    *p = (32 + ((moved / 4 + y / 4) & 127) + texture) as u8;
                }
            }
            VideoFrame::from_nv12(Timestamp::default(), WIDTH, HEIGHT, data)
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lines_round_trip_and_chatter_is_ignored() {
        let speed = EncoderSpeed {
            encoder: "h264_nvenc".into(),
            preset: Preset::Balanced,
            single: 270,
            pair: 265,
        };
        assert_eq!(EncoderSpeed::parse(&speed.line()), Some(speed.clone()));
        assert_eq!(speed.total(), 270);
        for bad in [
            "",
            "some driver chatter",
            "speed made_up 1 270 265",
            "speed h264_nvenc 9 270 265",
            "speed h264_nvenc 1 0 0",
        ] {
            assert_eq!(EncoderSpeed::parse(bad), None, "{bad}");
        }
    }

    /// Prints this PC's speeds: `cargo test -p estream-media --release speed -- --ignored --nocapture`.
    #[test]
    #[ignore = "measures the hardware encoders"]
    fn measures_this_pc() {
        let names: Vec<String> = encode::probe_names()
            .iter()
            .map(|n| n.to_string())
            .collect();
        measure_and_print(&names);
    }
}
