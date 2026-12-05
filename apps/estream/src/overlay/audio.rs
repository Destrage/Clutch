//! Sound for pages: the level and a coarse spectrum of one source or a canvas mix, sent to a
//! page about 30 times a second while it is connected and asks for it in its `clutch.json`.
//!
//! The audio thread only copies samples into a lock-free ring (dropping them when it is full),
//! never allocating or waiting. A worker thread does the analysis.

use super::PageSender;
use estream_core::{SourceId, Timestamp};
use estream_engine::audio_engine::{BLOCK, Block, SAMPLE_RATE, TRACKS, TrackSink};
use realfft::RealFftPlanner;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

/// FFT size (about 21 ms at 48 kHz).
const FFT: usize = 1024;
/// New samples between analyses: about 30 a second.
const HOP: usize = SAMPLE_RATE as usize / 30;
/// The spectrum's range.
const LOW_HZ: f32 = 40.0;
const HIGH_HZ: f32 = 16_000.0;
/// Band levels map -70..-10 dB to 0..1.
const FLOOR_DB: f32 = -70.0;
const RANGE_DB: f32 = 60.0;

/// The mixer side: copies the sound into the ring.
struct Tap {
    sources: Vec<SourceId>,
    ring: rtrb::Producer<f32>,
    stop: Arc<AtomicBool>,
}

impl Tap {
    fn copy(&mut self, block: &Block) {
        // All or nothing per block, so the analysis never sees a block cut short.
        if self.ring.slots() < BLOCK {
            return;
        }
        for i in 0..BLOCK {
            let _ = self.ring.push((block.l[i] + block.r[i]) * 0.5);
        }
    }
}

impl TrackSink for Tap {
    fn push(&mut self, _: Timestamp, tracks: &[Block; TRACKS]) {
        if self.sources.is_empty() {
            self.copy(&tracks[0]);
        }
    }

    fn sources(&self) -> &[SourceId] {
        &self.sources
    }

    fn push_source(&mut self, _: usize, block: &Block) {
        self.copy(block);
    }

    fn is_closed(&self) -> bool {
        self.stop.load(Ordering::Acquire)
    }
}

/// A running tap; dropping it stops the analysis and removes the sink from the mixer.
pub struct Analysis {
    stop: Arc<AtomicBool>,
}

impl Drop for Analysis {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Release);
    }
}

/// Starts analysing `source`'s sound (or the canvas mix when `None`) for the pages of `page`.
/// Returns the mixer sink to add to the canvas and the handle that keeps it running.
pub fn start(
    source: Option<SourceId>,
    bands: usize,
    page: String,
    pages: PageSender,
) -> std::io::Result<(Box<dyn TrackSink>, Analysis)> {
    let stop = Arc::new(AtomicBool::new(false));
    let (producer, consumer) = rtrb::RingBuffer::new(SAMPLE_RATE as usize / 4);
    let tap = Tap {
        sources: source.into_iter().collect(),
        ring: producer,
        stop: stop.clone(),
    };
    let worker_stop = stop.clone();
    std::thread::Builder::new()
        .name("clutch-page-audio".into())
        .spawn(move || analyse(consumer, bands, &page, &pages, &worker_stop))?;
    Ok((Box::new(tap), Analysis { stop }))
}

fn analyse(
    mut ring: rtrb::Consumer<f32>,
    bands: usize,
    page: &str,
    pages: &PageSender,
    stop: &AtomicBool,
) {
    let mut analyser = Analyser::new(bands);
    let mut fresh = 0usize;
    while !stop.load(Ordering::Acquire) {
        while let Ok(x) = ring.pop() {
            analyser.feed(x);
            fresh += 1;
        }
        if fresh >= HOP {
            fresh = 0;
            let (level, peak, bands) = analyser.analyse();
            let msg = serde_json::json!({
                "type": "audio",
                "audio": { "level": level, "peak": peak, "bands": bands },
            });
            pages.send(Some(page), &msg.to_string());
        }
        std::thread::sleep(Duration::from_millis(8));
    }
}

/// Keeps the last [`FFT`] samples and turns them into a level, a peak and band levels.
struct Analyser {
    history: Vec<f32>,
    at: usize,
    window: Vec<f32>,
    input: Vec<f32>,
    output: Vec<realfft::num_complex::Complex<f32>>,
    fft: Arc<dyn realfft::RealToComplex<f32>>,
    /// Each band's first and last FFT bin.
    edges: Vec<(usize, usize)>,
}

impl Analyser {
    fn new(bands: usize) -> Self {
        let fft = RealFftPlanner::<f32>::new().plan_fft_forward(FFT);
        let window = (0..FFT)
            .map(|i| 0.5 - 0.5 * (std::f32::consts::TAU * i as f32 / FFT as f32).cos())
            .collect();
        let bin_hz = SAMPLE_RATE as f32 / FFT as f32;
        let ratio = (HIGH_HZ / LOW_HZ).powf(1.0 / bands as f32);
        let edges = (0..bands)
            .map(|b| {
                let lo = LOW_HZ * ratio.powi(b as i32);
                let hi = lo * ratio;
                let first = ((lo / bin_hz).round() as usize).max(1);
                let last = ((hi / bin_hz).round() as usize).clamp(first, FFT / 2);
                (first, last)
            })
            .collect();
        Self {
            history: vec![0.0; FFT],
            at: 0,
            window,
            input: fft.make_input_vec(),
            output: fft.make_output_vec(),
            fft,
            edges,
        }
    }

    fn feed(&mut self, x: f32) {
        self.history[self.at] = x;
        self.at = (self.at + 1) % FFT;
    }

    fn analyse(&mut self) -> (f32, f32, Vec<f32>) {
        let mut sum = 0.0f32;
        let mut peak = 0.0f32;
        for i in 0..FFT {
            let x = self.history[(self.at + i) % FFT];
            sum += x * x;
            peak = peak.max(x.abs());
            self.input[i] = x * self.window[i];
        }
        let level = (sum / FFT as f32).sqrt();
        if self.fft.process(&mut self.input, &mut self.output).is_err() {
            return (level, peak, vec![0.0; self.edges.len()]);
        }
        // Amplitude of a full-scale sine with a Hann window: FFT / 4.
        let scale = 4.0 / FFT as f32;
        let bands = self
            .edges
            .iter()
            .map(|&(first, last)| {
                let m = self.output[first..=last]
                    .iter()
                    .map(|c| c.norm() * scale)
                    .fold(0.0f32, f32::max);
                let db = 20.0 * m.max(1e-9).log10();
                ((db - FLOOR_DB) / RANGE_DB).clamp(0.0, 1.0)
            })
            .map(|v| (v * 1000.0).round() / 1000.0)
            .collect();
        (level, peak, bands)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sine(hz: f32, amp: f32) -> impl Iterator<Item = f32> {
        (0..FFT * 2)
            .map(move |i| amp * (std::f32::consts::TAU * hz * i as f32 / SAMPLE_RATE as f32).sin())
    }

    #[test]
    fn a_tone_lights_its_band_only() {
        let mut a = Analyser::new(32);
        for x in sine(1000.0, 0.5) {
            a.feed(x);
        }
        let (level, peak, bands) = a.analyse();
        assert!((peak - 0.5).abs() < 0.01, "{peak}");
        assert!((level - 0.5 / 2f32.sqrt()).abs() < 0.01, "{level}");
        let loudest = bands
            .iter()
            .enumerate()
            .max_by(|a, b| a.1.total_cmp(b.1))
            .unwrap()
            .0;
        let (lo, hi) = a.edges[loudest];
        let bin_hz = SAMPLE_RATE as f32 / FFT as f32;
        assert!(lo as f32 * bin_hz <= 1050.0 && hi as f32 * bin_hz >= 950.0);
        assert!(bands[loudest] > 0.8, "{bands:?}");
        assert!(bands[0] < 0.2 && bands[31] < 0.2, "{bands:?}");
    }

    #[test]
    fn silence_is_zero() {
        let mut a = Analyser::new(8);
        let (level, peak, bands) = a.analyse();
        assert_eq!((level, peak), (0.0, 0.0));
        assert_eq!(bands, vec![0.0; 8]);
    }

    #[test]
    fn the_tap_drops_rather_than_waits() {
        let stop = Arc::new(AtomicBool::new(false));
        let (producer, mut consumer) = rtrb::RingBuffer::new(BLOCK + BLOCK / 2);
        let mut tap = Tap {
            sources: vec![],
            ring: producer,
            stop: stop.clone(),
        };
        let block = Block::SILENT;
        tap.copy(&block);
        tap.copy(&block); // no room for a whole block: skipped
        assert_eq!(consumer.slots(), BLOCK);
        while consumer.pop().is_ok() {}
        tap.copy(&block);
        assert_eq!(consumer.slots(), BLOCK);
        assert!(!tap.is_closed());
        drop(Analysis { stop });
        assert!(tap.is_closed());
    }
}
