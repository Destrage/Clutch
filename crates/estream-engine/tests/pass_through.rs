#![allow(clippy::unwrap_used, clippy::expect_used)]
//! Single-source pass-through: a canvas showing one full-canvas source is converted straight
//! from the source's texture, with the same result as compositing it.

use estream_core::{Alignment, BoundsMode, ItemTransform, Rational, Rgba8, Size, Timestamp};
use estream_engine::graph::RenderGraph;
use estream_engine::{
    PropertySchema, SourceContext, SourceError, SourceFrame, SourceRegistry, SourceType, VideoCore,
    VideoSource,
};
use estream_gpu::{GpuContext, GpuOptions, readback, wgpu};
use estream_project::{Project, SceneItem, SourceDef};
use glam::Vec2;
use serde_json::Value;
use std::sync::{Arc, OnceLock};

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

/// The preview and the canvas texture after one frame.
fn render(project: &Project) -> (Vec<u8>, Vec<u8>) {
    let gpu = gpu();
    let mut core = VideoCore::new(gpu.clone(), registry());
    core.sync(Arc::new(RenderGraph::build(project, 1)), Timestamp::ZERO);
    let outputs = core.render_now(Timestamp::ZERO);
    let frame = outputs[0].latest().unwrap();
    (
        readback::read_texture(&gpu, frame.preview).unwrap(),
        readback::read_texture(&gpu, frame.canvas).unwrap(),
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
    let (composited, canvas) = render(&project(false, false));
    let (direct, direct_canvas) = render(&project(true, false));
    assert!(
        canvas.iter().any(|&b| b != 0),
        "the composite drew the canvas"
    );
    assert!(
        direct_canvas.iter().all(|&b| b == 0),
        "pass-through leaves the canvas undrawn"
    );
    let diff = worst(&composited, &direct);
    assert!(diff <= 1, "previews differ by up to {diff}");
}

#[test]
fn an_overlay_brings_the_composite_back() {
    let (composited, _) = render(&project(false, true));
    let (direct, canvas) = render(&project(true, true));
    assert!(
        canvas.iter().any(|&b| b != 0),
        "composited with the overlay"
    );
    assert_eq!(composited, direct);
}
