#![allow(clippy::unwrap_used, clippy::expect_used)]
//! Single-source pass-through: a canvas showing one full-canvas source is converted straight
//! from the source's texture, with the same result as compositing it.

use estream_core::{
    Alignment, BoundsMode, CanvasId, ItemId, ItemTransform, Rational, Rgba8, Size, Timestamp,
};
use estream_engine::graph::{RenderGraph, SourceOutput, ViewState};
use estream_engine::{
    Engine, EngineConfig, PropertySchema, SourceContext, SourceError, SourceFrame, SourceRegistry,
    SourceType, VideoCore, VideoSource,
};
use estream_gpu::{GpuContext, GpuOptions, readback, wgpu};
use estream_project::{FilterDef, Project, SceneItem, SourceDef};
use glam::Vec2;
use serde_json::Value;
use std::sync::{Arc, OnceLock};
use std::time::{Duration, Instant};

const W: u32 = 64;
const H: u32 = 32;

fn gpu() -> GpuContext {
    static GPU: OnceLock<GpuContext> = OnceLock::new();
    GPU.get_or_init(|| {
        GpuContext::new_headless(&GpuOptions::default())
            .or_else(|_| {
                GpuContext::new_headless(&GpuOptions {
                    force_software: true,
                    ..Default::default()
                })
            })
            .expect("GPU adapter")
    })
    .clone()
}

/// A fixed picture with some see-through pixels, like a capture; offers its texture for
/// pass-through when `direct` is set.
struct Picture {
    view: wgpu::TextureView,
    binding: wgpu::BindGroup,
    direct: bool,
}

impl Picture {
    fn new(ctx: &SourceContext<'_>, settings: &Value) -> Self {
        let mut rgba = Vec::new();
        for i in 0..W * H {
            rgba.extend_from_slice(&[
                (i * 37 % 256) as u8,
                (i * 91 % 256) as u8,
                (i * 13 % 256) as u8,
                if i % 9 == 0 { 60 } else { 255 },
            ]);
        }
        let texture =
            ctx.gpu
                .create_render_texture("picture", W, H, wgpu::TextureFormat::Rgba8UnormSrgb);
        ctx.gpu.queue.write_texture(
            texture.as_image_copy(),
            &rgba,
            wgpu::TexelCopyBufferLayout {
                offset: 0,
                bytes_per_row: Some(W * 4),
                rows_per_image: Some(H),
            },
            texture.size(),
        );
        let view = texture.create_view(&Default::default());
        Self {
            binding: ctx.compositor.create_source_binding(ctx.gpu, &view),
            view,
            direct: settings["direct"].as_bool().unwrap_or(false),
        }
    }
}

impl VideoSource for Picture {
    fn update(&mut self, _: &SourceContext<'_>, settings: &Value) -> Result<(), SourceError> {
        self.direct = settings["direct"].as_bool().unwrap_or(false);
        Ok(())
    }

    fn tick(&mut self, _: &SourceContext<'_>, _: &mut wgpu::CommandEncoder, _: Timestamp) {}

    fn frame(&self) -> Option<SourceFrame<'_>> {
        Some(SourceFrame {
            binding: &self.binding,
            size: Size::new(W as f32, H as f32),
        })
    }

    fn direct_view(&self) -> Option<&wgpu::TextureView> {
        self.direct.then_some(&self.view)
    }
}

fn registry() -> SourceRegistry {
    let mut r = SourceRegistry::with_builtins();
    r.register(SourceType::new(
        "picture",
        "Picture",
        "",
        |_| PropertySchema::default(),
        |ctx, settings| Ok(Box::new(Picture::new(ctx, settings))),
    ));
    r
}

/// A canvas with a dark blue background showing the picture over the whole canvas, plus an
/// optional small overlay.
fn project(direct: bool, overlay: bool) -> Project {
    let mut project = Project::new_default(W, H, Rational::fps(30));
    project.canvases[0].background = Rgba8::new(10, 20, 90, 255);
    let scene = project.canvases[0].active_scene.unwrap();
    let picture = SourceDef::new(
        "Picture",
        "picture",
        serde_json::json!({ "direct": direct }),
    );
    let mut item = SceneItem::source(picture.id);
    item.transform = ItemTransform {
        bounds_mode: BoundsMode::Stretch,
        bounds: Vec2::new(W as f32, H as f32),
        bounds_alignment: Alignment::TopLeft,
        ..Default::default()
    };
    let mut items = vec![item];
    let mut sources = vec![picture];
    if overlay {
        let color = SourceDef::new(
            "Box",
            "color",
            serde_json::json!({ "color": Rgba8::new(255, 255, 0, 255), "width": 8, "height": 8 }),
        );
        items.push(SceneItem::source(color.id));
        sources.push(color);
    }
    project.sources.extend(sources);
    let scene = project.scenes.iter_mut().find(|s| s.id == scene).unwrap();
    scene.items.extend(items);
    project
}

/// The preview after one frame, and whether the canvas was composited.
fn render(project: &Project) -> (Vec<u8>, bool) {
    let gpu = gpu();
    let mut core = VideoCore::new(gpu.clone(), registry());
    core.sync(Arc::new(RenderGraph::build(project, 1)), Timestamp::ZERO);
    let outputs = core.render_now(Timestamp::ZERO);
    let frame = outputs[0].latest().unwrap();
    (
        readback::read_texture(&gpu, frame.preview).unwrap(),
        core.is_composited(outputs[0].id),
    )
}

fn worst(a: &[u8], b: &[u8]) -> i32 {
    a.iter()
        .zip(b)
        .map(|(x, y)| (*x as i32 - *y as i32).abs())
        .max()
        .unwrap()
}

#[test]
fn a_lone_full_canvas_source_skips_the_composite_with_the_same_picture() {
    let (composited, was_composited) = render(&project(false, false));
    let (direct, direct_composited) = render(&project(true, false));
    assert!(was_composited, "the composite drew the canvas");
    assert!(
        !direct_composited,
        "pass-through never makes the 16-bit canvases"
    );
    let diff = worst(&composited, &direct);
    assert!(diff <= 1, "previews differ by up to {diff}");
}

#[test]
fn an_overlay_brings_the_composite_back() {
    let (composited, _) = render(&project(false, true));
    let (direct, composited_now) = render(&project(true, true));
    assert!(composited_now, "composited with the overlay");
    assert_eq!(composited, direct);
}

/// `project` with its first source recorded on its own at `size`: its picture as an encoder
/// gets it (NV12), and whether it was composited.
fn render_alone(project: &Project, size: (u32, u32), background: Rgba8) -> (Vec<u8>, bool) {
    let output = SourceOutput {
        id: CanvasId::new(),
        item: ItemId::new(),
        source: project.sources[0].id,
        width: size.0,
        height: size.1,
        fps: Rational::fps(30),
        background,
    };
    let view = ViewState {
        source_outputs: vec![output],
        ..Default::default()
    };
    let mut core = VideoCore::new(gpu(), registry());
    let graph = RenderGraph::build_with(project, 1, &view, Timestamp::ZERO);
    core.sync(Arc::new(graph), Timestamp::ZERO);
    core.render_now(Timestamp::ZERO);
    let composited = core.is_composited(output.id);

    let config = EngineConfig {
        gpu: Some(gpu()),
        registry: registry(),
        ..Default::default()
    };
    let engine = Engine::start(project.clone(), config).unwrap();
    let id = engine.add_source_output(output.source, size, output.fps, background);
    let (tx, rx) = crossbeam_channel::bounded(8);
    engine.video_tap().add(id, tx);
    // Later than the first frames, which may come before the source's picture.
    let mut data = Vec::new();
    for _ in 0..6 {
        let frame = rx.recv_timeout(Duration::from_secs(20)).expect("a frame");
        assert_eq!((frame.width, frame.height), size);
        data = frame.data.clone();
    }
    engine.remove_source_output(id);
    // The encoder gets nothing more once the output is gone.
    let until = Instant::now() + Duration::from_secs(10);
    while engine.render_graph().canvases.iter().any(|c| c.id == id) {
        assert!(Instant::now() < until, "the output is still there");
        std::thread::sleep(Duration::from_millis(5));
    }
    (data, composited)
}

const BLACK: Rgba8 = Rgba8::new(0, 0, 0, 255);

#[test]
fn a_source_alone_is_not_composited_even_when_no_scene_shows_it() {
    let mut p = project(true, true);
    let (shown, composited) = render_alone(&p, (W, H), BLACK);
    assert!(!composited, "the encoder reads the source's own texture");
    // Hidden, the picture is the same; the overlay is never on it.
    for scene in &mut p.scenes {
        scene.items.clear();
    }
    let (hidden, composited) = render_alone(&p, (W, H), BLACK);
    assert!(!composited);
    assert_eq!(shown, hidden);
    p.sources[0].settings = serde_json::json!({ "direct": false });
    let (drawn, composited) = render_alone(&p, (W, H), BLACK);
    assert!(composited);
    assert!(worst(&drawn, &hidden) <= 3, "{}", worst(&drawn, &hidden));
}

#[test]
fn a_source_alone_keeps_its_shape_and_filters() {
    // A file twice as high as the 2:1 source: its picture in the middle, nothing beside it.
    let mut p = project(true, false);
    let (tall, composited) = render_alone(&p, (W, W), BLACK);
    assert!(composited);
    let row = |y: u32| &tall[(y * W) as usize..((y + 1) * W) as usize];
    assert!(row(4).iter().all(|y| *y <= 17), "black above");
    assert!(row(W - 4).iter().all(|y| *y <= 17), "black below");
    assert!(row(W / 2).iter().any(|y| *y > 60), "the picture between");

    let (plain, _) = render_alone(&p, (W, H), BLACK);
    let (green, _) = render_alone(&p, (W, H), Rgba8::new(0, 255, 0, 255));
    assert_ne!(plain, green, "see-through parts show the background");

    p.sources[0].filters.push(FilterDef {
        id: "grey".into(),
        kind: "color_correction".into(),
        enabled: true,
        settings: serde_json::json!({ "saturation": 0.0 }),
    });
    let (grey, _) = render_alone(&p, (W, H), BLACK);
    let chroma = &grey[(W * H) as usize..];
    assert!(
        chroma.iter().all(|c| (126..=130).contains(c)),
        "no color left"
    );
}
