//! Whether the graphics card can keep up with every encode a setup runs, from the encoder speeds
//! `estream_media::speed` measured, and what to change when it can't.

use crate::settings::Settings;
use estream_core::{CanvasId, SourceId};
use estream_media::speed::{EncoderSpeed, HEIGHT, WIDTH};
use estream_media::{OutputSize, Preset, RecordingSettings, Service, SourceSize, encode, halves};

/// The share of an encoder's measured speed the encodes may use. Games slow the encoder down and
/// frames don't arrive evenly, so the rest is kept free.
pub const LIMIT: f64 = 0.7;

/// A canvas, as far as encoding it goes.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Canvas {
    pub id: CanvasId,
    pub width: u32,
    pub height: u32,
    pub fps: f64,
}

/// An output that needs an encode.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Output {
    /// By position in the settings' destinations.
    Stream(usize),
    Replay,
    Recording,
    /// A source recorded to its own file.
    Source,
}

/// A source recorded to its own file, as far as encoding it goes.
#[derive(Clone, Debug, PartialEq)]
pub struct SourceLoad {
    pub source: SourceId,
    pub name: String,
    pub width: u32,
    pub height: u32,
    /// Of the recorded canvas.
    pub fps: f64,
    /// The source has no more than half those frames.
    pub slow: bool,
}

/// What to say before one more source is recorded that may not fit.
#[derive(Clone, Debug, PartialEq)]
pub struct SourceAdvice {
    pub text: String,
    /// What the button for `smaller` says ("" when nothing fits).
    pub fix: String,
    pub smaller: Option<(SourceSize, bool)>,
}

/// What encodes next to the streams.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Also {
    /// The replay buffer runs, or will once a game starts (clip mode).
    pub replay: bool,
    /// A recording is running.
    pub recording: bool,
}

/// One encode and the outputs it feeds.
#[derive(Clone, Debug, PartialEq)]
pub struct Encode {
    pub outputs: Vec<Output>,
    canvas: CanvasId,
    /// What the encoder reads; outputs share an encode when this and the frames are the same.
    settings: RecordingSettings,
    pub width: u32,
    pub height: u32,
    pub fps: f64,
    /// The source, for a source recorded on its own.
    source: Option<String>,
}

impl Encode {
    /// The work, in 1080p frames a second.
    fn cost(&self) -> f64 {
        self.width as f64 * self.height as f64 * self.fps / (WIDTH as f64 * HEIGHT as f64)
    }

    /// E.g. "Twitch + Kick, 1920 × 1080 at 60 fps".
    pub fn label(&self, settings: &Settings) -> String {
        let names: Vec<&str> = self
            .outputs
            .iter()
            .map(|o| match o {
                Output::Stream(i) => settings
                    .destinations
                    .get(*i)
                    .map_or("Stream", |d| d.name.as_str()),
                Output::Replay => "Replay buffer",
                Output::Recording => "Recording",
                Output::Source => self.source.as_deref().unwrap_or("Source"),
            })
            .collect();
        format!(
            "{}, {} × {} at {} fps",
            names.join(" + "),
            self.width,
            self.height,
            self.fps.round()
        )
    }
}

/// Everything the load depends on besides the settings.
#[derive(Clone, Debug, Default)]
pub struct Context {
    /// The open setup's canvases, the main one first.
    pub canvases: Vec<Canvas>,
    pub speeds: Vec<EncoderSpeed>,
    pub also: Also,
    /// Sources recorded to files of their own.
    pub sources: Vec<SourceLoad>,
}

impl Context {
    /// The encodes `settings` would run.
    pub fn encodes(&self, settings: &Settings) -> Vec<Encode> {
        let mut list = Vec::new();
        for (i, d) in settings.destinations.iter().enumerate() {
            if d.enabled {
                self.add(&mut list, Output::Stream(i), &d.stream.encoder_settings());
            }
        }
        let rec = &settings.recording;
        if self.also.replay {
            self.add(&mut list, Output::Replay, &rec.for_replay());
        }
        if self.also.recording && !rec.sources_only {
            let canvases = if rec.all_canvases {
                self.canvases.iter().map(|c| Some(c.id)).collect()
            } else {
                vec![rec.canvas]
            };
            for canvas in canvases {
                let one = RecordingSettings {
                    canvas,
                    ..rec.clone()
                };
                self.add(&mut list, Output::Recording, &one);
            }
        }
        for s in &self.sources {
            let (width, height, half) = rec.source_file(s.width, s.height, s.fps, s.slow);
            let encoder = self.resolve(rec);
            list.push(Encode {
                outputs: vec![Output::Source],
                // Nothing else shows only this source.
                canvas: CanvasId::new(),
                settings: estream_media::video_settings(rec, &encoder),
                width,
                height,
                fps: s.fps / if half { 2.0 } else { 1.0 },
                source: Some(s.name.clone()),
            });
        }
        list
    }

    /// What to say before `source` is recorded as well, if the graphics card may not keep up.
    pub fn with_source(&self, settings: &Settings, source: SourceLoad) -> Option<SourceAdvice> {
        let mut all = self.clone();
        all.sources.retain(|s| s.source != source.source);
        all.sources.push(source.clone());
        all.load(settings).filter(|l| *l > LIMIT)?;
        let label = |s: &Settings| {
            let encodes = all.encodes(s);
            encodes.last().map(|e| e.label(s)).unwrap_or_default()
        };
        let rec = &settings.recording;
        let smaller = [
            (SourceSize::P720, rec.source_half_fps, "Use 720p"),
            (rec.source_size, true, "Use half the frame rate"),
            (SourceSize::P720, true, "Use 720p and half the frame rate"),
        ]
        .into_iter()
        .filter(|(size, half, _)| (*size, *half) != (rec.source_size, rec.source_half_fps))
        .find(|(size, half, _)| {
            let mut s = settings.clone();
            s.recording.source_size = *size;
            s.recording.source_half_fps = *half;
            all.fits(&s)
        });
        let others = if self.encodes(settings).is_empty() {
            "Its file could lose frames."
        } else {
            "It comes on top of what is encoded already, so your stream and recordings could lose \
             frames too."
        };
        let mut text = format!(
            "Your graphics card may not keep up with {}. {others}",
            label(settings)
        );
        if smaller.is_some() {
            text.push_str(
                " A smaller file fits. That applies to every source you record; you can change \
                 it in Settings, Recording.",
            );
        }
        Some(SourceAdvice {
            text,
            fix: smaller.map_or(String::new(), |s| s.2.into()),
            smaller: smaller.map(|s| (s.0, s.1)),
        })
    }

    fn add(&self, list: &mut Vec<Encode>, output: Output, s: &RecordingSettings) {
        let canvas = s
            .canvas
            .and_then(|id| self.canvases.iter().find(|c| c.id == id))
            .or(self.canvases.first());
        let Some(canvas) = canvas else { return };
        let encoder = self.resolve(s);
        let format = s.size.format(s.half_fps, canvas.fps);
        let (width, height) = format.size(canvas.width, canvas.height);
        let encode = Encode {
            outputs: vec![output],
            canvas: canvas.id,
            settings: estream_media::video_settings(s, &encoder),
            width,
            height,
            fps: canvas.fps / format.step.max(1) as f64,
            source: None,
        };
        let same = |e: &&mut Encode| {
            e.canvas == encode.canvas
                && e.settings == encode.settings
                && (e.width, e.height, e.fps) == (encode.width, encode.height, encode.fps)
        };
        match list.iter_mut().find(same) {
            Some(shared) => shared.outputs.push(output),
            None => list.push(encode),
        }
    }

    /// The encoder that would be used: "auto" is the first that opens.
    fn resolve(&self, s: &RecordingSettings) -> String {
        if s.encoder != "auto" {
            return s.encoder.clone();
        }
        encode::choose(s).map_or_else(|_| s.encoder.clone(), |e| e.name.to_owned())
    }

    /// The speed of the GPU that runs `encoder` at `preset`. Only H.264 is measured; the other
    /// codecs run on the same engines and count as H.264.
    fn speed(&self, encoder: &str, preset: Preset) -> Option<&EncoderSpeed> {
        let vendor = encode::vendor(encoder)?;
        self.speeds
            .iter()
            .find(|s| s.preset == preset && encode::vendor(&s.encoder) == Some(vendor))
    }

    /// The load on the busiest graphics card: 1.0 is all it can encode. `None` when no encode
    /// runs on a measured encoder.
    pub fn load(&self, settings: &Settings) -> Option<f64> {
        // Nothing measured: don't wait for the encoder probe either.
        if self.speeds.is_empty() {
            return None;
        }
        let mut per_gpu: Vec<(u32, f64)> = Vec::new();
        let mut worst: Option<f64> = None;
        for e in self.encodes(settings) {
            let Some(speed) = self.speed(&e.settings.encoder, e.settings.preset) else {
                continue;
            };
            let vendor = encode::vendor(&e.settings.encoder).unwrap_or_default();
            let share = e.cost() / speed.total().max(1) as f64;
            let sum = match per_gpu.iter_mut().find(|(v, _)| *v == vendor) {
                Some((_, sum)) => {
                    *sum += share;
                    *sum
                }
                None => {
                    per_gpu.push((vendor, share));
                    share
                }
            };
            // One encode never uses more than one of the GPU's encoder engines.
            let alone = e.cost() / speed.single.max(1) as f64;
            worst = Some(worst.unwrap_or(0.0).max(sum).max(alone));
        }
        worst
    }

    fn fits(&self, settings: &Settings) -> bool {
        self.load(settings).is_none_or(|l| l <= LIMIT)
    }

    /// Changes `settings` until the encodes fit, in the order that costs the picture least:
    /// share encodes, a faster preset, then 720p and half the frame rate for the largest encode
    /// first. Returns the load before and after, or `None` when nothing had to change.
    pub fn fit(&self, settings: &mut Settings) -> Option<(f64, f64)> {
        let before = self.load(settings).filter(|l| *l > LIMIT)?;
        self.share(settings);
        while !self.fits(settings) && self.faster_preset(settings) {}
        while !self.fits(settings) && self.shrink_largest(settings) {}
        let after = self.load(settings).unwrap_or(before);
        Some((before, after))
    }

    /// Gives destinations that differ only in bitrate the lowest of theirs, one group at a time
    /// until everything fits. A custom server keeps its own bitrate.
    fn share(&self, settings: &mut Settings) {
        let encodes = self.encodes(settings);
        for (k, first) in encodes.iter().enumerate() {
            if self.fits(settings) {
                return;
            }
            let without_rate = |e: &Encode| RecordingSettings {
                bitrate_kbps: 0,
                ..e.settings.clone()
            };
            let alike = |e: &&Encode| {
                e.canvas == first.canvas
                    && (e.width, e.height, e.fps) == (first.width, first.height, first.fps)
                    && without_rate(e) == without_rate(first)
            };
            // Each group is handled once, at its first encode; software encodes don't load the
            // graphics card.
            let measured = self.speed(&first.settings.encoder, first.settings.preset);
            if measured.is_none() || encodes[..k].iter().any(|e| alike(&e)) {
                continue;
            }
            let streams: Vec<usize> = encodes
                .iter()
                .filter(alike)
                .flat_map(|e| &e.outputs)
                .filter_map(|o| match o {
                    Output::Stream(i) => Some(*i),
                    _ => None,
                })
                .filter(|i| settings.destinations[*i].stream.service != Service::Custom)
                .collect();
            let lowest = streams
                .iter()
                .map(|i| settings.destinations[*i].stream.bitrate_kbps)
                .min();
            if let Some(kbps) = lowest {
                for i in streams {
                    settings.destinations[i].stream.bitrate_kbps = kbps;
                }
            }
        }
    }

    /// The next faster preset for everything that encodes on a measured GPU. False when all are
    /// at the fastest.
    fn faster_preset(&self, settings: &mut Settings) -> bool {
        let slowest = |p: Preset| match p {
            Preset::Quality => Some(Preset::Balanced),
            Preset::Balanced => Some(Preset::Performance),
            Preset::Performance => None,
        };
        let mut changed = false;
        for e in self.encodes(settings) {
            let Some(next) = slowest(e.settings.preset) else {
                continue;
            };
            if self.speed(&e.settings.encoder, next).is_none() {
                continue;
            }
            for o in e.outputs {
                match o {
                    Output::Stream(i) => settings.destinations[i].stream.preset = next,
                    Output::Replay | Output::Recording | Output::Source => {
                        settings.recording.preset = next
                    }
                }
                changed = true;
            }
        }
        changed
    }

    /// Makes the largest encode that can still shrink smaller: 720p first (a game at 60 fps
    /// looks better small than at 30), then half the frame rate. False when none can.
    fn shrink_largest(&self, settings: &mut Settings) -> bool {
        let mut encodes = self.encodes(settings);
        encodes.retain(|e| self.speed(&e.settings.encoder, e.settings.preset).is_some());
        // Sources keep their size: starting one asks.
        encodes.retain(|e| e.source.is_none());
        encodes.sort_by(|a, b| b.cost().total_cmp(&a.cost()));
        for e in encodes {
            let smaller = e.width.min(e.height) > 720;
            if !smaller && !halves(true, e.fps) {
                continue;
            }
            for o in &e.outputs {
                let (size, half) = match o {
                    Output::Stream(i) => {
                        let s = &mut settings.destinations[*i].stream;
                        (&mut s.size, &mut s.half_fps)
                    }
                    Output::Replay => {
                        let r = &mut settings.recording;
                        (&mut r.replay_size, &mut r.replay_half_fps)
                    }
                    Output::Recording => {
                        let r = &mut settings.recording;
                        (&mut r.size, &mut r.half_fps)
                    }
                    Output::Source => continue,
                };
                if smaller {
                    *size = OutputSize::P720;
                } else {
                    *half = true;
                }
            }
            self.cap_bitrates(settings, &e.outputs);
            return true;
        }
        false
    }

    /// Lowers the streams in `outputs` to their platforms' ceiling for the smaller picture, all
    /// to the same bitrate so they go on sharing their encode.
    fn cap_bitrates(&self, settings: &mut Settings, outputs: &[Output]) {
        let encodes = self.encodes(settings);
        let streams = || {
            outputs.iter().filter_map(|o| match o {
                Output::Stream(i) => Some(*i),
                _ => None,
            })
        };
        let lowest = streams()
            .filter_map(|i| {
                let e = encodes
                    .iter()
                    .find(|e| e.outputs.contains(&Output::Stream(i)))?;
                let s = &settings.destinations[i].stream;
                let ceiling = s.service.ceiling_kbps(e.width, e.height, e.fps);
                Some(s.bitrate_kbps.min(ceiling.unwrap_or(u32::MAX)))
            })
            .min();
        if let Some(kbps) = lowest {
            for i in streams() {
                settings.destinations[i].stream.bitrate_kbps = kbps;
            }
        }
    }

    /// What the Go live check says when the encodes don't fit: the largest ones by name.
    pub fn warning(&self, settings: &Settings) -> Option<String> {
        self.load(settings).filter(|l| *l > LIMIT)?;
        let mut encodes = self.encodes(settings);
        encodes.retain(|e| self.speed(&e.settings.encoder, e.settings.preset).is_some());
        encodes.sort_by(|a, b| b.cost().total_cmp(&a.cost()));
        let largest: Vec<String> = encodes.iter().take(2).map(|e| e.label(settings)).collect();
        Some(match encodes.len() {
            1 => format!("Your graphics card may not keep up with {}", largest[0]),
            n => format!(
                "Your graphics card may not keep up with encoding {n} videos at once. The largest: {}",
                largest.join("; ")
            ),
        })
    }
}

/// The load line above Optimize's changes.
pub fn load_line((before, after): (f64, f64)) -> String {
    let percent = |l: f64| format!("{}%", (l * 100.0).round());
    let (before, now) = (percent(before), percent(after));
    format!(
        "Graphics card's encoder: {} busy{}",
        if before == now {
            now
        } else {
            format!("{before} → {now}")
        },
        if after > LIMIT {
            " (still a lot: stream to fewer canvases)"
        } else {
            ""
        }
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::settings::DestinationConfig;

    /// An NVENC with `engines` engines that encodes `balanced` 1080p frames a second on each.
    fn nvenc(balanced: u32, engines: u32) -> Vec<EncoderSpeed> {
        [
            (Preset::Performance, balanced * 5 / 2),
            (Preset::Balanced, balanced),
            (Preset::Quality, balanced * 4 / 5),
        ]
        .map(|(preset, single)| EncoderSpeed {
            encoder: "h264_nvenc".into(),
            preset,
            single,
            pair: single * engines,
        })
        .into()
    }

    fn stream(service: Service, kbps: u32, canvas: CanvasId) -> DestinationConfig {
        let mut d = DestinationConfig {
            name: service.label().into(),
            enabled: true,
            ..Default::default()
        };
        d.stream.service = service;
        d.stream.encoder = "h264_nvenc".into();
        d.stream.bitrate_kbps = kbps;
        d.stream.canvas = Some(canvas);
        d
    }

    /// The setup from the 2026-12-18 logs: Twitch and Kick on 1080p60, YouTube on an ultrawide
    /// canvas of its own.
    fn two_canvases(speeds: Vec<EncoderSpeed>) -> (Context, Settings) {
        let canvas = |width, height| Canvas {
            id: CanvasId::new(),
            width,
            height,
            fps: 60.0,
        };
        let canvases = vec![canvas(1920, 1080), canvas(3440, 1440)];
        let mut settings = Settings::default();
        settings.recording.encoder = "h264_nvenc".into();
        settings.destinations = vec![
            stream(Service::Twitch, 6_000, canvases[0].id),
            stream(Service::Kick, 8_000, canvases[0].id),
            stream(Service::YouTube, 20_000, canvases[1].id),
        ];
        let context = Context {
            canvases,
            speeds,
            also: Also::default(),
            sources: Vec::new(),
        };
        (context, settings)
    }

    #[test]
    fn each_canvas_and_bitrate_is_an_encode() {
        let (c, mut s) = two_canvases(nvenc(266, 1));
        assert_eq!(c.encodes(&s).len(), 3);
        // 120 + 143 of 266 fps: no room for the game.
        let load = c.load(&s).unwrap();
        assert!((load - 0.99).abs() < 0.01, "{load}");
        s.destinations[1].stream.bitrate_kbps = 6_000;
        let shared = c.encodes(&s);
        assert_eq!(shared.len(), 2);
        assert_eq!(shared[0].outputs, [Output::Stream(0), Output::Stream(1)]);
        assert_eq!(shared[0].label(&s), "Twitch + Kick, 1920 × 1080 at 60 fps");
        s.destinations[2].enabled = false;
        assert_eq!(c.encodes(&s).len(), 1, "disabled destinations don't encode");
    }

    #[test]
    fn a_second_engine_halves_the_load_but_not_for_one_encode() {
        let (one, s) = two_canvases(nvenc(266, 1));
        let two = Context {
            speeds: nvenc(266, 2),
            ..one.clone()
        };
        let (a, b) = (one.load(&s).unwrap(), two.load(&s).unwrap());
        assert!(b < a * 0.6, "{a} {b}");
        // The ultrawide encode alone takes 143 of one engine's 266.
        let mut alone = s.clone();
        alone.destinations.drain(..2);
        assert_eq!(one.load(&alone), two.load(&alone));
    }

    #[test]
    fn a_fast_card_keeps_its_settings() {
        let (c, mut s) = two_canvases(nvenc(283, 2));
        let before = s.clone();
        assert_eq!(c.fit(&mut s), None);
        assert!(s.destinations == before.destinations);
        assert_eq!(c.warning(&s), None);
    }

    #[test]
    fn sharing_is_enough_when_only_the_bitrates_differ() {
        let (c, mut s) = two_canvases(nvenc(160, 1));
        s.destinations.truncate(2);
        let (before, after) = c.fit(&mut s).unwrap();
        assert!(before > LIMIT && after <= LIMIT, "{before} {after}");
        for d in &s.destinations {
            assert_eq!(d.stream.bitrate_kbps, 6_000);
            assert_eq!(d.stream.preset, Preset::Balanced);
            assert_eq!(
                (d.stream.size, d.stream.half_fps),
                (OutputSize::Canvas, false)
            );
        }
    }

    #[test]
    fn one_engine_with_two_canvases_gets_a_faster_preset_too() {
        let (c, mut s) = two_canvases(nvenc(266, 1));
        assert!(
            c.warning(&s)
                .unwrap()
                .contains("3 videos at once. The largest: YouTube")
        );
        let (_, after) = c.fit(&mut s).unwrap();
        assert!(after <= LIMIT, "{after}");
        assert_eq!(s.destinations[1].stream.bitrate_kbps, 6_000);
        assert_eq!(s.destinations[2].stream.bitrate_kbps, 20_000);
        for d in &s.destinations {
            assert_eq!(d.stream.preset, Preset::Performance);
            assert_eq!(d.stream.size, OutputSize::Canvas);
        }
    }

    #[test]
    fn a_slow_card_shrinks_the_largest_first() {
        let (c, mut s) = two_canvases(nvenc(100, 1));
        let (_, after) = c.fit(&mut s).unwrap();
        assert!(after <= LIMIT, "{after}");
        assert_eq!(s.destinations[2].stream.size, OutputSize::P720);
        assert!(
            s.destinations[2].stream.bitrate_kbps <= 8_000,
            "YouTube's 720p ceiling"
        );
        assert_eq!(s.destinations[0].stream.size, OutputSize::Canvas);
        assert!(s.destinations.iter().all(|d| d.enabled));
    }

    #[test]
    fn hopeless_cards_stop_at_the_smallest() {
        let (c, mut s) = two_canvases(nvenc(10, 1));
        let fit = c.fit(&mut s).unwrap();
        assert!(fit.1 > LIMIT && fit.1 < fit.0);
        for d in &s.destinations {
            assert_eq!((d.stream.size, d.stream.half_fps), (OutputSize::P720, true));
        }
        assert!(load_line(fit).contains("still a lot"));
        assert_eq!(load_line((0.48, 0.48)), "Graphics card's encoder: 48% busy");
        assert_eq!(
            load_line((0.98, 0.3)),
            "Graphics card's encoder: 98% → 30% busy"
        );
    }

    #[test]
    fn unmeasured_encoders_have_no_load() {
        let (c, mut s) = two_canvases(Vec::new());
        assert_eq!(c.load(&s), None);
        assert_eq!(c.warning(&s), None);
        assert_eq!(c.fit(&mut s), None);
        // Software encoders aren't the graphics card's.
        let (c, mut s) = two_canvases(nvenc(10, 1));
        for d in &mut s.destinations {
            d.stream.encoder = "libopenh264".into();
        }
        assert_eq!(c.load(&s), None);
    }

    #[test]
    fn the_replay_buffer_and_recording_count() {
        let (mut c, s) = two_canvases(nvenc(266, 1));
        let streams = c.load(&s).unwrap();
        c.also.replay = true;
        assert!(c.load(&s).unwrap() > streams);
        // A recording at the same settings as the replay buffer shares its encode.
        let replay = c.encodes(&s).len();
        c.also.recording = true;
        assert_eq!(c.encodes(&s).len(), replay);
    }

    #[test]
    fn different_gpus_are_counted_apart() {
        let (mut c, mut s) = two_canvases(nvenc(266, 1));
        let all = c.load(&s).unwrap();
        c.speeds.push(EncoderSpeed {
            encoder: "h264_qsv".into(),
            preset: Preset::Balanced,
            single: 400,
            pair: 400,
        });
        s.destinations[2].stream.encoder = "h264_qsv".into();
        assert!(c.load(&s).unwrap() < all);
    }

    fn source(name: &str, width: u32, height: u32, slow: bool) -> SourceLoad {
        SourceLoad {
            source: SourceId::new(),
            name: name.into(),
            width,
            height,
            fps: 60.0,
            slow,
        }
    }

    #[test]
    fn a_recorded_source_is_an_encode_of_its_own() {
        let (mut c, s) = two_canvases(nvenc(1000, 2));
        c.also.recording = true;
        let before = c.encodes(&s).len();
        c.sources = vec![
            source("Game", 2560, 1440, false),
            source("Webcam", 1280, 720, true),
        ];
        let all = c.encodes(&s);
        assert_eq!(all.len(), before + 2, "never shared with a canvas");
        assert_eq!(all[before].label(&s), "Game, 2560 × 1440 at 60 fps");
        assert_eq!(all[before + 1].label(&s), "Webcam, 1280 × 720 at 30 fps");
        assert_eq!(c.warning(&s), None);
    }

    #[test]
    fn recording_only_sources_leaves_the_canvas_out() {
        let (mut c, mut s) = two_canvases(nvenc(1000, 2));
        let streams = c.encodes(&s).len();
        c.also.recording = true;
        c.sources = vec![source("Webcam", 1280, 720, true)];
        s.recording.all_canvases = true;
        s.recording.sources_only = true;
        assert_eq!(c.encodes(&s).len(), streams + 1);
    }

    #[test]
    fn a_source_that_does_not_fit_comes_with_a_smaller_size() {
        // One Twitch stream takes 60 of 220 frames a second; 154 may be used.
        let (c, mut s) = two_canvases(nvenc(220, 1));
        s.destinations.truncate(1);
        let webcam = source("Webcam", 1280, 720, true);
        assert_eq!(c.with_source(&s, webcam), None, "fits without a question");
        // 107 more at its own size.
        let game = source("Game", 2560, 1440, false);
        let advice = c.with_source(&s, game.clone()).unwrap();
        assert!(advice.text.contains("Game, 2560 × 1440 at 60 fps"));
        assert_eq!(advice.smaller, Some((SourceSize::P720, false)));
        assert_eq!(advice.fix, "Use 720p");
        s.recording.source_size = SourceSize::P720;
        assert_eq!(c.with_source(&s, game.clone()), None);
        // Nothing helps when the stream alone is too much already.
        let full = Context {
            speeds: nvenc(100, 1),
            ..c.clone()
        };
        let advice = full.with_source(&s, game).unwrap();
        assert_eq!((advice.smaller, advice.fix.as_str()), (None, ""));
        // An unknown card: no question.
        let unknown = Context {
            speeds: Vec::new(),
            ..c
        };
        assert_eq!(
            unknown.with_source(&s, source("Game", 3840, 2160, false)),
            None
        );
    }

    #[test]
    fn optimize_leaves_recorded_sources_their_size() {
        let (mut c, mut s) = two_canvases(nvenc(266, 1));
        c.sources = vec![source("Game", 2560, 1440, false)];
        c.fit(&mut s).unwrap();
        assert_eq!(s.recording.source_size, SourceSize::Own);
        assert!(!s.recording.source_half_fps);
    }
}
