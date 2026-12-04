#![allow(clippy::unwrap_used, clippy::expect_used)]
//! Measures what the 16-bit float canvas costs against an 8-bit sRGB one (task 5.5 of
//! `improve-pipeline-performance`): one 1080p frame drawn into the canvas (the composite's
//! write) and read three times (preview + Y, UV, a second output), on every GPU.
//!
//! `cargo test --release -p estream-gpu --test canvas_format_bench -- --ignored --nocapture`

use estream_gpu::adapters::{AdapterPick, list};
use estream_gpu::{GpuContext, GpuOptions, wgpu};
use std::time::Instant;

const W: u32 = 1920;
const H: u32 = 1080;
const FRAMES: u32 = 600;

const SHADER: &str = "
@group(0) @binding(0) var src: texture_2d<f32>;
@vertex fn vs(@builtin(vertex_index) i: u32) -> @builtin(position) vec4<f32> {
    let uv = vec2<f32>(f32((i << 1u) & 2u), f32(i & 2u));
    return vec4<f32>(uv * 2.0 - 1.0, 0.0, 1.0);
}
@fragment fn draw(@builtin(position) p: vec4<f32>) -> @location(0) vec4<f32> {
    let c = textureLoad(src, vec2<i32>(p.xy), 0);
    return vec4<f32>(c.rgb * c.a, 1.0);
}
@fragment fn read(@builtin(position) p: vec4<f32>) -> @location(0) vec4<f32> {
    let c = textureLoad(src, vec2<i32>(p.xy), 0);
    return vec4<f32>(dot(c.rgb, vec3<f32>(0.2126, 0.7152, 0.0722)), 0.0, 0.0, 1.0);
}
";

fn texture(gpu: &GpuContext, format: wgpu::TextureFormat) -> wgpu::Texture {
    gpu.device.create_texture(&wgpu::TextureDescriptor {
        label: None,
        size: wgpu::Extent3d {
            width: W,
            height: H,
            depth_or_array_layers: 1,
        },
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format,
        usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::TEXTURE_BINDING,
        view_formats: &[],
    })
}

/// Milliseconds of GPU time per frame (wall clock over many frames, GPU-bound).
fn run(gpu: &GpuContext, canvas_format: wgpu::TextureFormat) -> f64 {
    let device = &gpu.device;
    let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
        label: None,
        source: wgpu::ShaderSource::Wgsl(SHADER.into()),
    });
    let layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
        label: None,
        entries: &[wgpu::BindGroupLayoutEntry {
            binding: 0,
            visibility: wgpu::ShaderStages::FRAGMENT,
            ty: wgpu::BindingType::Texture {
                sample_type: wgpu::TextureSampleType::Float { filterable: false },
                view_dimension: wgpu::TextureViewDimension::D2,
                multisampled: false,
            },
            count: None,
        }],
    });
    let pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
        label: None,
        bind_group_layouts: &[Some(&layout)],
        immediate_size: 0,
    });
    let pipeline = |entry: &str, format: wgpu::TextureFormat| {
        device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: None,
            layout: Some(&pipeline_layout),
            vertex: wgpu::VertexState {
                module: &shader,
                entry_point: Some("vs"),
                compilation_options: Default::default(),
                buffers: &[],
            },
            primitive: Default::default(),
            depth_stencil: None,
            multisample: Default::default(),
            fragment: Some(wgpu::FragmentState {
                module: &shader,
                entry_point: Some(entry),
                compilation_options: Default::default(),
                targets: &[Some(format.into())],
            }),
            multiview_mask: None,
            cache: None,
        })
    };
    let draw = pipeline("draw", canvas_format);
    let read = pipeline("read", wgpu::TextureFormat::R8Unorm);
    let source = texture(gpu, wgpu::TextureFormat::Bgra8UnormSrgb);
    let canvas = texture(gpu, canvas_format);
    let out = texture(gpu, wgpu::TextureFormat::R8Unorm);
    let group = |t: &wgpu::Texture| {
        device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: None,
            layout: &layout,
            entries: &[wgpu::BindGroupEntry {
                binding: 0,
                resource: wgpu::BindingResource::TextureView(&t.create_view(&Default::default())),
            }],
        })
    };
    let (from_source, from_canvas) = (group(&source), group(&canvas));
    let out_view = out.create_view(&Default::default());
    let canvas_view = canvas.create_view(&Default::default());
    let pass = |enc: &mut wgpu::CommandEncoder,
                p: &wgpu::RenderPipeline,
                g: &wgpu::BindGroup,
                target: &wgpu::TextureView| {
        let mut pass = enc.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: None,
            color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                view: target,
                depth_slice: None,
                resolve_target: None,
                ops: wgpu::Operations {
                    load: wgpu::LoadOp::Clear(wgpu::Color::BLACK),
                    store: wgpu::StoreOp::Store,
                },
            })],
            depth_stencil_attachment: None,
            timestamp_writes: None,
            occlusion_query_set: None,
            multiview_mask: None,
        });
        pass.set_pipeline(p);
        pass.set_bind_group(0, g, &[]);
        pass.draw(0..3, 0..1);
    };
    let frame = |n: u32| {
        for _ in 0..n {
            let mut enc = device.create_command_encoder(&Default::default());
            pass(&mut enc, &draw, &from_source, &canvas_view);
            for _ in 0..3 {
                pass(&mut enc, &read, &from_canvas, &out_view);
            }
            gpu.queue.submit([enc.finish()]);
        }
        let _ = device.poll(wgpu::PollType::wait_indefinitely());
    };
    frame(60); // warm up
    let start = Instant::now();
    frame(FRAMES);
    start.elapsed().as_secs_f64() * 1000.0 / FRAMES as f64
}

#[test]
#[ignore = "benchmark"]
fn canvas_format_cost() {
    for info in list().into_iter().filter(|g| !g.software) {
        let gpu = GpuContext::new_headless(&GpuOptions {
            adapter: Some(AdapterPick::of(&info)),
            ..Default::default()
        })
        .unwrap();
        let f16 = run(&gpu, wgpu::TextureFormat::Rgba16Float);
        let srgb8 = run(&gpu, wgpu::TextureFormat::Rgba8UnormSrgb);
        println!(
            "{}: 16-bit float {f16:.3} ms, 8-bit sRGB {srgb8:.3} ms per 1080p frame ({:.0}% less)",
            gpu.info.name,
            (1.0 - srgb8 / f16) * 100.0
        );
    }
}
