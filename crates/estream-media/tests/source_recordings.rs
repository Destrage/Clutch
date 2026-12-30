//! Sources recorded to files of their own.
#![allow(clippy::unwrap_used, clippy::expect_used)]

mod common;

use common::{gpu, probe, shared_runner, temp_dir, video_frames, wait_frames};
use estream_core::{
    Alignment, BoundsMode, ItemTransform, Rational, Rgba8, Size, SourceId, Timestamp,
};
use estream_engine::{
    Command, Engine, EngineConfig, PropertySchema, SourceContext, SourceError, SourceFrame,
    SourceRegistry, SourceStatus, SourceType, VideoSource,
};
use estream_gpu::wgpu;
use estream_media::frames::FrameReader;
use estream_media::{
    MAX_SOURCE_RECORDINGS, OutputStats, Recording, RecordingSettings, SourceRecording, SourceSize,
    source_format,
};
use estream_project::{FilterDef, Project, SceneItem, SourceDef};
use serde_json::{Value, json};
use std::path::Path;
use std::sync::atomic::Ordering;
use std::time::{Duration, Instant};

/// A grey picture that gets brighter with every frame it is asked for, starting over every 2 s:
/// files that show the same grey were filmed at the same moment.
struct Ramp {
    view: wgpu::TextureView,
    binding: wgpu::BindGroup,
    size: (u32, u32),
    rate: Option<f64>,
    ready: bool,
    off: bool,
    ticks: u32,
}

impl Ramp {
    fn new(ctx: &SourceContext<'_>, s: &Value) -> Self {
        let size = (
            s["width"].as_u64().unwrap_or(640) as u32,
            s["height"].as_u64().unwrap_or(360) as u32,
        );
        let format = wgpu::TextureFormat::Rgba8UnormSrgb;
        let texture = ctx
            .gpu
            .create_render_texture("ramp", size.0, size.1, format);
        let view = texture.create_view(&Default::default());
        Self {
            binding: ctx.compositor.create_source_binding(ctx.gpu, &view),
            view,
            size,
            rate: s["rate"].as_f64(),
            ready: s["ready"].as_bool().unwrap_or(true),
            off: s["off"].as_bool().unwrap_or(false),
            ticks: 0,
        }
    }
}

/// Luma steps between two frames of the ramp.
const STEP: u32 = 3;

impl VideoSource for Ramp {
    fn update(&mut self, ctx: &SourceContext<'_>, s: &Value) -> Result<(), SourceError> {
        let ticks = self.ticks;
        *self = Self::new(ctx, s);
        self.ticks = ticks;
        Ok(())
    }

    fn tick(&mut self, _: &SourceContext<'_>, encoder: &mut wgpu::CommandEncoder, _: Timestamp) {
        self.ticks += 1;
        let v = f64::from(20 + (self.ticks % 60) * STEP) / 255.0;
        let linear = ((v + 0.055) / 1.055).powf(2.4);
        encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some("ramp"),
            color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                view: &self.view,
                depth_slice: None,
                resolve_target: None,
                ops: wgpu::Operations {
                    load: wgpu::LoadOp::Clear(wgpu::Color {
                        r: linear,
                        g: linear,
                        b: linear,
                        a: 1.0,
                    }),
                    store: wgpu::StoreOp::Store,
                },
            })],
            ..Default::default()
        });
    }

    fn frame(&self) -> Option<SourceFrame<'_>> {
        self.ready.then_some(SourceFrame {
            binding: &self.binding,
            size: Size::new(self.size.0 as f32, self.size.1 as f32),
        })
    }

    fn status(&self) -> SourceStatus {
        match self.off {
            true => SourceStatus::Off,
            false => SourceStatus::Active,
        }
    }

    fn direct_view(&self) -> Option<&wgpu::TextureView> {
        Some(&self.view)
    }

    fn frame_rate(&self) -> Option<f64> {
        self.rate
    }
}

fn registry() -> SourceRegistry {
    let mut r = SourceRegistry::with_builtins();
    let ramp = |kind: &str| {
        SourceType::new(
            kind,
            "Ramp",
            "",
            |_| PropertySchema::default(),
            |ctx, s| Ok(Box::new(Ramp::new(ctx, s))),
        )
    };
    r.register(ramp("ramp"));
    r.register(ramp("ramp_sound").with_audio(|_| {
        let mut tone = estream_audio::tone::ToneSource::default();
        estream_audio::AudioSource::update(
            &mut tone,
            &json!({ "frequency": 1000.0, "level_db": -12.0 }),
        )?;
        Ok(Box::new(tone))
    }));
    r
}

fn def(name: &str, kind: &str, settings: Value) -> SourceDef {
    SourceDef::new(name, kind, settings)
}

/// A 640x360@30 canvas that shows the first of `sources`; the rest are in no scene.
fn engine(sources: Vec<SourceDef>) -> Engine {
    let mut p = Project::new_default(640, 360, Rational::fps(30));
    let mut item = SceneItem::source(sources[0].id);
    item.transform = ItemTransform {
        bounds_mode: BoundsMode::Stretch,
        bounds: [640.0, 360.0].into(),
        bounds_alignment: Alignment::TopLeft,
        ..Default::default()
    };
    p.scenes[0].items = vec![item];
    p.sources = sources;
    let config = EngineConfig {
        gpu: Some(gpu()),
        registry: registry(),
        ..Default::default()
    };
    let engine = Engine::start(p, config).unwrap();
    // Until every source has a picture (or won't have one).
    until(|| engine.source_infos().values().any(|i| i.drawn.is_some()));
    engine
}

fn until(mut done: impl FnMut() -> bool) {
    let start = Instant::now();
    while !done() {
        assert!(start.elapsed() < Duration::from_secs(20), "took too long");
        std::thread::sleep(Duration::from_millis(10));
    }
}

fn wait(stats: &OutputStats, frames: u64) {
    until(|| {
        if let Some(e) = stats.error.lock().unwrap().clone() {
            panic!("recording failed: {e}");
        }
        stats.frames.load(Ordering::Relaxed) >= frames
    });
}

fn settings(dir: &Path) -> RecordingSettings {
    RecordingSettings {
        folder: dir.to_path_buf(),
        ..Default::default()
    }
}

/// The brightness of a file's picture at `t` seconds, at `(x, y)` of its size.
fn luma(path: &Path, t: f64, x: f64, y: f64) -> u8 {
    let mut r = FrameReader::open(path).unwrap();
    let (w, h) = (r.width as usize, r.height as usize);
    let f = r.frame_at(t).unwrap().unwrap();
    f.data[(h as f64 * y) as usize * w + (w as f64 * x) as usize]
}

/// The peak of the file's audio track `track`, the encoder's start left out.
fn peak(path: &Path, track: usize) -> f32 {
    use estream_media::ffmpeg;
    let mut input = ffmpeg::format::input(path).unwrap();
    let audio = |s: &ffmpeg::Stream| s.parameters().medium() == ffmpeg::media::Type::Audio;
    let stream = input.streams().filter(audio).nth(track).unwrap();
    let index = stream.index();
    let mut decoder = ffmpeg::codec::context::Context::from_parameters(stream.parameters())
        .unwrap()
        .decoder()
        .audio()
        .unwrap();
    let mut frame = ffmpeg::frame::Audio::empty();
    let (mut peak, mut n) = (0.0f32, 0);
    for (s, packet) in input.packets() {
        if s.index() != index {
            continue;
        }
        decoder.send_packet(&packet).unwrap();
        while decoder.receive_frame(&mut frame).is_ok() {
            n += 1;
            if n > 5 {
                peak = frame
                    .plane::<f32>(0)
                    .iter()
                    .fold(peak, |p, s| p.max(s.abs()));
            }
        }
    }
    peak
}

#[test]
fn a_hidden_source_is_recorded_at_its_own_size_with_its_own_sound_first() {
    let shown = def("Camera", "ramp", json!({}));
    let hidden = def(
        "Game: 1/2",
        "ramp_sound",
        json!({ "width": 801, "height": 451 }),
    );
    let id = hidden.id;
    let engine = engine(vec![shown, hidden]);
    until(|| source_format(&engine, id, &settings(Path::new("."))).is_ok());
    let dir = temp_dir("source-alone");
    let rec = SourceRecording::start(&engine, id, &settings(&dir)).unwrap();
    wait(rec.stats(), 45);
    assert_eq!(engine.snapshot().canvases.len(), 1, "no canvas was added");
    let path = rec.stop(&engine).unwrap();
    let name = path.file_name().unwrap().to_string_lossy().into_owned();
    assert!(name.contains("(Game"), "{name}");
    let p = probe(&path);
    let video = p.video.unwrap();
    assert_eq!((video.1, video.2), (800, 450));
    assert!(p.starts_with_key);
    assert_eq!(
        p.audio_names,
        [Some("Game: 1/2".to_owned()), Some("Full mix".to_owned())]
    );
    assert_eq!(p.audio_default, [true, false], "players play its own sound");
    assert!(peak(&path, 0) > 0.1, "its sound: {}", peak(&path, 0));
    assert!(peak(&path, 1) < 0.001, "no scene has it");
    until(|| engine.render_graph().canvases.len() == 1);
}

#[test]
fn a_source_without_sound_carries_the_full_mix() {
    let camera = def("Camera", "ramp", json!({ "rate": 15.0 }));
    let id = camera.id;
    let mut mic = def("Mic", "audio_test_tone", json!({ "level_db": -12.0 }));
    mic.audio.global = true;
    let engine = engine(vec![camera, mic]);
    let dir = temp_dir("source-mix");
    // Settings for the canvas's files don't change what a source's file has.
    let set = RecordingSettings {
        tracks: 0b11,
        source_tracks: true,
        ..settings(&dir)
    };
    let rec = SourceRecording::start(&engine, id, &set).unwrap();
    wait(rec.stats(), 25);
    let path = rec.stop(&engine).unwrap();
    let p = probe(&path);
    assert_eq!(p.audio_names, [Some("Full mix".to_owned())]);
    assert!(peak(&path, 0) > 0.1);
    // The camera has 15 frames a second, half of the canvas's.
    if !shared_runner() {
        let (_, fps) = video_frames(&path);
        assert!((fps - 15.0).abs() < 1.0, "{fps} fps");
    }
    let audio_only = engine.snapshot().sources[1].id;
    assert!(SourceRecording::start(&engine, audio_only, &set).is_err());
}

#[test]
fn the_full_mix_can_be_left_out_next_to_own_sound() {
    let game = def("Game", "ramp_sound", json!({}));
    let camera = def("Camera", "ramp", json!({}));
    let (game_id, camera_id) = (game.id, camera.id);
    let engine = engine(vec![game, camera]);
    let dir = temp_dir("source-no-mix");
    let set = RecordingSettings {
        source_full_mix: false,
        ..settings(&dir)
    };
    let game = SourceRecording::start(&engine, game_id, &set).unwrap();
    let camera = SourceRecording::start(&engine, camera_id, &set).unwrap();
    wait(game.stats(), 30);
    wait(camera.stats(), 30);
    let game = game.stop(&engine).unwrap();
    let camera = camera.stop(&engine).unwrap();
    let p = probe(&game);
    assert_eq!(p.audio_names, [Some("Game".to_owned())]);
    assert_eq!(p.audio_default, [true]);
    assert!(peak(&game, 0) > 0.1, "its own sound");
    // Without sound of its own, the mix stays.
    assert_eq!(probe(&camera).audio_names, [Some("Full mix".to_owned())]);
}

#[test]
fn record_takes_the_marked_sources_along_from_the_same_moment() {
    let shown = def("Shown", "ramp", json!({}));
    let id = shown.id;
    let broken = def("Unplugged", "ramp", json!({ "ready": false }));
    let gone = SourceId::new();
    let marked = [id, broken.id, gone];
    let engine = engine(vec![shown, broken]);
    let dir = temp_dir("source-along");
    let rec = Recording::start_with(&engine, &settings(&dir), &marked).unwrap();
    assert_eq!(rec.sources.len(), 1);
    assert_eq!(rec.file_count(), 2);
    assert_eq!(rec.left_out[0].0, "Unplugged");
    assert_eq!(rec.left_out.len(), 2);
    wait_frames(&rec, 40);
    wait(rec.sources[0].stats(), 40);
    let paths = rec.stop_all(&engine).unwrap();
    assert_eq!(paths.len(), 2);
    // Both show the same source: the same grey at the same time, give or take a frame.
    for t in [0.0, 0.5, 1.0] {
        let (a, b) = (luma(&paths[0], t, 0.5, 0.5), luma(&paths[1], t, 0.5, 0.5));
        // A frame is STEP on the ramp's full range, a little less in video range.
        let apart = i32::from(a).abs_diff(i32::from(b));
        // The ramp starting over between the two is a jump of the whole range.
        assert!(
            apart <= STEP + 1 || apart >= 50 * STEP,
            "{a} and {b} at {t} s"
        );
    }
    let (a, b) = (probe(&paths[0]), probe(&paths[1]));
    if !shared_runner() {
        assert!((a.duration - b.duration).abs() < 0.2);
    }
    assert_eq!(b.audio_names, [Some("Full mix".to_owned())]);
}

#[test]
fn only_sources_are_recorded_without_a_canvas() {
    let shown = def("Shown", "ramp", json!({}));
    let other = def("Other", "ramp", json!({ "width": 320, "height": 180 }));
    let broken = def("Unplugged", "ramp", json!({ "ready": false }));
    let (a, b, c) = (shown.id, other.id, broken.id);
    let engine = engine(vec![shown, other, broken]);
    until(|| {
        engine
            .source_infos()
            .get(&b)
            .is_some_and(|i| i.drawn.is_some())
    });
    let picture = |p: &Path| probe(p).video.map(|(_, w, h)| (w, h)).unwrap();
    let dir = temp_dir("only-sources");
    let only = RecordingSettings {
        sources_only: true,
        all_canvases: true,
        ..settings(&dir)
    };

    // Nothing to record: no recording and no file.
    assert!(Recording::start_with(&engine, &only, &[]).is_err());
    let why = Recording::start_with(&engine, &only, &[c]).err().unwrap();
    assert!(why.to_string().contains("Unplugged"), "{why}");
    assert!(std::fs::read_dir(&dir).map_or(true, |mut d| d.next().is_none()));

    let mut rec = Recording::start_with(&engine, &only, &[c, a, b]).unwrap();
    assert_eq!((rec.file_count(), rec.left_out.len()), (2, 1));
    assert!(rec.canvas_stats().is_none());
    assert_eq!(rec.path, rec.sources[0].path);
    for s in &rec.sources {
        wait(s.stats(), 40);
    }
    // The first one ends by itself; the other stands for the recording from then on.
    let first = rec.sources.remove(0);
    let first = first.stop_in_background(&engine).recv().unwrap().unwrap();
    wait(rec.stats().unwrap(), 60);
    let paths = rec.stop_all(&engine).unwrap();
    assert_eq!(paths.len(), 1);
    assert_eq!(picture(&first), (640, 360));
    assert_eq!(picture(&paths[0]), (320, 180));
    assert_eq!(std::fs::read_dir(&dir).unwrap().count(), 2);
}

#[test]
fn a_source_that_changes_size_or_goes_away_keeps_a_whole_file() {
    let shown = def("Shown", "ramp", json!({}));
    let window = def("Window", "ramp", json!({ "width": 640, "height": 360 }));
    let id = window.id;
    let engine = engine(vec![shown, window]);
    let dir = temp_dir("source-change");
    let set = RecordingSettings {
        source_background: Rgba8::new(0, 0, 0, 255),
        ..settings(&dir)
    };
    until(|| source_format(&engine, id, &set).is_ok());
    let rec = SourceRecording::start(&engine, id, &set).unwrap();
    wait(rec.stats(), 20);
    // A tall window: fitted between black sides.
    let tall = json!({ "width": 200, "height": 400 });
    engine
        .execute(Command::SetSourceSettings {
            source: id,
            settings: tall,
        })
        .unwrap();
    let so_far = rec.stats().frames.load(Ordering::Relaxed);
    wait(rec.stats(), so_far + 40);
    engine
        .execute(Command::RemoveSource { source: id })
        .unwrap();
    std::thread::sleep(Duration::from_millis(200));
    let path = rec.stop(&engine).unwrap();
    let p = probe(&path);
    let video = p.video.unwrap();
    assert_eq!((video.1, video.2), (640, 360));
    let end = video_frames(&path).0 as f64 / 30.0 - 0.3;
    assert!(luma(&path, 0.1, 0.05, 0.5) > 18, "the whole width at first");
    assert!(luma(&path, end, 0.05, 0.5) <= 18, "black beside it later");
    assert!(luma(&path, end, 0.5, 0.5) > 18);
}

#[test]
fn a_source_that_loses_its_device_is_black_until_it_is_back() {
    let camera = def("Camera", "ramp", json!({}));
    let id = camera.id;
    let engine = engine(vec![camera]);
    let dir = temp_dir("source-lost");
    let rec = SourceRecording::start(&engine, id, &settings(&dir)).unwrap();
    for ready in [true, false, true] {
        engine
            .execute(Command::SetSourceSettings {
                source: id,
                settings: json!({ "ready": ready }),
            })
            .unwrap();
        let so_far = rec.stats().frames.load(Ordering::Relaxed);
        wait(rec.stats(), so_far + 30);
    }
    let path = rec.stop(&engine).unwrap();
    let frames = video_frames(&path).0;
    let end = frames as f64 / 30.0;
    let greys: Vec<u8> = (0..20)
        .map(|i| luma(&path, end * f64::from(i) / 20.0, 0.5, 0.5))
        .collect();
    let black = |g: &u8| *g <= 18;
    assert!(!black(&greys[0]) && !black(&greys[19]), "{greys:?}");
    assert!(greys[7..13].iter().any(black), "{greys:?}");
}

#[test]
fn a_camera_that_is_off_is_not_recorded_and_the_reason_says_so() {
    let shown = def("Game", "ramp", json!({}));
    let camera = def("Camera", "ramp", json!({ "ready": false, "off": true }));
    let id = camera.id;
    let engine = engine(vec![shown, camera]);
    let dir = temp_dir("source-off");
    let why = SourceRecording::start(&engine, id, &settings(&dir)).err();
    assert!(why.unwrap().to_string().contains("its camera is off"));
}

#[test]
fn the_format_follows_filters_and_settings() {
    let mut source = def("Wide", "ramp", json!({ "width": 1920, "height": 1080 }));
    source.filters.push(FilterDef {
        id: "crop".into(),
        kind: "crop_pad".into(),
        enabled: true,
        settings: json!({ "left": 480, "right": 480 }),
    });
    let id = source.id;
    let engine = engine(vec![source]);
    let mut set = settings(Path::new("."));
    // The crop's first picture comes a moment after the source's.
    let cropped = Ok((960, 1080, Rational::fps(30)));
    until(|| source_format(&engine, id, &set) == cropped);
    set.source_size = SourceSize::P720;
    let (w, h, _) = source_format(&engine, id, &set).unwrap();
    assert_eq!((w, h), (720, 810));
    engine
        .execute(Command::SetSourceSettings {
            source: id,
            settings: json!({ "width": 1000, "height": 20 }),
        })
        .unwrap();
    until(|| source_format(&engine, id, &set).is_err_and(|e| e.contains("small")));
    assert_eq!(MAX_SOURCE_RECORDINGS, 4);
}

/// Prints what each way of recording costs: `cargo test --release -p estream-media --test
/// source_recordings -- --ignored --nocapture cost`.
#[test]
#[ignore = "a measurement, not a check"]
fn cost_next_to_a_canvas() {
    let canvas = (1920, 1080, Rational::fps(60));
    let game = def("Game", "ramp", json!({ "width": 2560, "height": 1440 }));
    let webcam = json!({ "width": 1280, "height": 720, "rate": 30.0 });
    let webcam = def("Webcam", "ramp", webcam);
    let fit = |id, (w, h): (u32, u32)| {
        let mut item = SceneItem::source(id);
        item.transform = ItemTransform {
            bounds_mode: BoundsMode::Stretch,
            bounds: [w as f32, h as f32].into(),
            bounds_alignment: Alignment::TopLeft,
            ..Default::default()
        };
        item
    };
    for (what, extra_canvas, alone) in [
        ("canvas only", false, &[][..]),
        ("canvas + webcam file", false, &[webcam.id][..]),
        ("canvas + game file", false, &[game.id][..]),
        ("canvas + both files", false, &[webcam.id, game.id][..]),
        ("canvas + a 1440p canvas with the game", true, &[][..]),
    ] {
        let mut p = Project::new_default(canvas.0, canvas.1, canvas.2);
        p.scenes[0].items = vec![fit(game.id, (1920, 1080)), fit(webcam.id, (480, 270))];
        p.sources = vec![game.clone(), webcam.clone()];
        if extra_canvas {
            let mut c = estream_project::Canvas::new("Game", 2560, 1440, canvas.2);
            let mut scene = estream_project::Scene::new("Game", c.id);
            scene.items = vec![fit(game.id, (2560, 1440))];
            c.active_scene = Some(scene.id);
            p.canvases.push(c);
            p.scenes.push(scene);
        }
        let config = EngineConfig {
            gpu: Some(gpu()),
            registry: registry(),
            ..Default::default()
        };
        let engine = Engine::start(p, config).unwrap();
        // As with the studio open: canvases draw their previews.
        engine.set_preview_wanted(true);
        std::thread::sleep(Duration::from_secs(1));
        let dir = temp_dir("source-cost");
        let set = RecordingSettings {
            all_canvases: true,
            ..settings(&dir)
        };
        let rec = Recording::start_with(&engine, &set, alone).unwrap();
        std::thread::sleep(Duration::from_secs(7));
        rec.poll(&engine);
        let t = engine.video_timings().unwrap();
        let dropped: u64 = rec
            .sources
            .iter()
            .map(|s| s.stats().dropped.load(Ordering::Relaxed))
            .sum();
        let lagged: u64 = engine
            .canvas_outputs()
            .iter()
            .map(|c| c.stats.lagged.load(Ordering::Relaxed))
            .sum();
        println!(
            "{what}: {} files, video thread {:.2} ms a frame (p95 {:.2}), dropped {} + {dropped}, late {lagged}, encoder {}",
            rec.file_count(),
            t.total.avg.as_secs_f64() * 1e3,
            t.total.p95.as_secs_f64() * 1e3,
            rec.stats().unwrap().dropped.load(Ordering::Relaxed),
            rec.stats().unwrap().encoder.lock().unwrap(),
        );
        rec.stop_all(&engine).unwrap();
        engine.shutdown();
        let _ = std::fs::remove_dir_all(&dir);
    }
}
