//! 3D models (avatars): a small lit renderer with its own depth buffer and antialiasing.
//!
//! [`ModelRenderer`] holds the pipelines and is shared. A [`ModelScene`] belongs to one avatar: it
//! draws a [`Model`] into a square picture ([`ModelScene::draw`]) and places that over a camera
//! picture or on transparent ([`ModelScene::place`]). The square is only as large as the model on
//! screen, so a small head in a large camera picture stays cheap.

use crate::{GpuContext, SourceBindings};
use glam::{Mat4, Vec3};
use std::sync::Arc;
use wgpu::util::DeviceExt;

const SAMPLES: u32 = 4;
const COLOR: wgpu::TextureFormat = wgpu::TextureFormat::Rgba16Float;
const DEPTH: wgpu::TextureFormat = wgpu::TextureFormat::Depth32Float;
/// What [`ModelScene::place`] writes: linear when loaded, straight alpha.
pub const MODEL_OUTPUT_FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Rgba8UnormSrgb;
/// Sizes the square picture is drawn at. Few steps, so a moving head rarely needs new textures.
const SIZES: [u32; 6] = [192, 288, 432, 648, 972, 1458];

#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq, bytemuck::Pod, bytemuck::Zeroable)]
pub struct ModelVertex {
    pub position: [f32; 3],
    pub normal: [f32; 3],
}

/// How a part looks. Colors are linear.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Material {
    pub color: [f32; 3],
    pub metal: f32,
    pub rough: f32,
    /// Clear gloss on top (car paint), 0–1.
    pub coat: f32,
    /// Light the part gives off.
    pub glow: [f32; 3],
    /// Color showing where the surface is worn, and how much of it is (0–1).
    pub wear_color: [f32; 3],
    pub wear: f32,
    /// Unevenness and how fine it is.
    pub bump: f32,
    pub bump_scale: f32,
}

impl Default for Material {
    fn default() -> Self {
        Self {
            color: [0.8; 3],
            metal: 0.0,
            rough: 0.5,
            coat: 0.0,
            glow: [0.0; 3],
            wear_color: [0.0; 3],
            wear: 0.0,
            bump: 0.0,
            bump_scale: 6.0,
        }
    }
}

/// Geometry of one part, drawn with one material and one transform.
#[derive(Clone, Debug, Default)]
pub struct MeshData {
    pub vertices: Vec<ModelVertex>,
    pub indices: Vec<u32>,
}

/// Geometry on the GPU.
#[derive(Debug)]
pub struct Model {
    vertices: wgpu::Buffer,
    indices: wgpu::Buffer,
    /// First index, index count and base vertex of each part.
    parts: Vec<(u32, u32, i32)>,
}

impl Model {
    /// Uploads the parts. Indices past a part's vertices are dropped with their triangle.
    pub fn new(gpu: &GpuContext, meshes: &[MeshData]) -> Self {
        let (mut vertices, mut indices, mut parts) = (Vec::new(), Vec::new(), Vec::new());
        for mesh in meshes {
            let first = indices.len();
            let count = mesh.vertices.len() as u32;
            let (triangles, _) = mesh.indices.as_chunks::<3>();
            let valid = triangles.iter().filter(|t| t.iter().all(|i| *i < count));
            indices.extend(valid.flatten().copied());
            parts.push((
                first as u32,
                (indices.len() - first) as u32,
                vertices.len() as i32,
            ));
            vertices.extend_from_slice(&mesh.vertices);
        }
        // Buffers can't be empty.
        if vertices.is_empty() || indices.is_empty() {
            vertices.push(ModelVertex::default());
            indices.extend([0; 3]);
        }
        let buffer = |label, contents: &[u8], usage| {
            gpu.device
                .create_buffer_init(&wgpu::util::BufferInitDescriptor {
                    label: Some(label),
                    contents,
                    usage,
                })
        };
        Self {
            vertices: buffer(
                "model vertices",
                bytemuck::cast_slice(&vertices),
                wgpu::BufferUsages::VERTEX,
            ),
            indices: buffer(
                "model indices",
                bytemuck::cast_slice(&indices),
                wgpu::BufferUsages::INDEX,
            ),
            parts,
        }
    }
}

/// One part of the model this frame.
#[derive(Clone, Copy, Debug)]
pub struct PartState {
    pub transform: Mat4,
    pub material: Material,
    /// Bends the shape into a "U": moves its points up by this times their squared distance from
    /// the middle, before the transform.
    pub bend: f32,
}

#[repr(C)]
#[derive(Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
struct ViewUniform {
    view_proj: [[f32; 4]; 4],
    eye: [f32; 4],
}

#[repr(C)]
#[derive(Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
struct PartUniform {
    model: [[f32; 4]; 4],
    normal: [[f32; 4]; 4],
    color: [f32; 4],
    glow: [f32; 4],
    wear: [f32; 4],
    surface: [f32; 4],
}

impl PartUniform {
    fn new(state: &PartState) -> Self {
        let m = &state.material;
        let with = |[r, g, b]: [f32; 3], a: f32| [r, g, b, a];
        // Parts squashed flat (closed eyes) have no inverse; their normals don't matter much.
        let inverse = state.transform.inverse().transpose();
        let normal = if inverse.is_finite() {
            inverse
        } else {
            state.transform
        };
        Self {
            model: state.transform.to_cols_array_2d(),
            normal: normal.to_cols_array_2d(),
            color: with(m.color, m.metal),
            glow: with(m.glow, m.rough.clamp(0.03, 1.0)),
            wear: with(m.wear_color, m.wear),
            surface: [m.coat, m.bump, m.bump_scale, state.bend],
        }
    }
}

/// Pipelines for drawing models, shared by every avatar.
#[derive(Debug)]
pub struct ModelRenderer {
    view_layout: wgpu::BindGroupLayout,
    part_layout: wgpu::BindGroupLayout,
    place_layout: wgpu::BindGroupLayout,
    draw: wgpu::RenderPipeline,
    place: wgpu::RenderPipeline,
    sampler: wgpu::Sampler,
    /// Background for avatars without a camera picture.
    nothing: wgpu::BindGroup,
}

fn uniform_entry(binding: u32, size: usize, dynamic: bool) -> wgpu::BindGroupLayoutEntry {
    wgpu::BindGroupLayoutEntry {
        binding,
        visibility: wgpu::ShaderStages::VERTEX_FRAGMENT,
        ty: wgpu::BindingType::Buffer {
            ty: wgpu::BufferBindingType::Uniform,
            has_dynamic_offset: dynamic,
            min_binding_size: wgpu::BufferSize::new(size as u64),
        },
        count: None,
    }
}

impl ModelRenderer {
    /// Compiles shaders, which can take a while: not for the video thread.
    pub fn new(gpu: &GpuContext, bindings: &SourceBindings) -> Arc<Self> {
        let device = &gpu.device;
        let layout = |label, entries: &[wgpu::BindGroupLayoutEntry]| {
            device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
                label: Some(label),
                entries,
            })
        };
        let view_layout = layout(
            "model view",
            &[uniform_entry(0, size_of::<ViewUniform>(), false)],
        );
        let part_layout = layout(
            "model part",
            &[uniform_entry(0, size_of::<PartUniform>(), true)],
        );
        let place_layout = layout(
            "model place",
            &[
                uniform_entry(0, 16, false),
                wgpu::BindGroupLayoutEntry {
                    binding: 1,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Float { filterable: true },
                        view_dimension: wgpu::TextureViewDimension::D2,
                        multisampled: false,
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 2,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
                    count: None,
                },
            ],
        );
        let pipeline = |label,
                        source: &str,
                        layouts: [&wgpu::BindGroupLayout; 2],
                        buffers: &[Option<wgpu::VertexBufferLayout<'_>>],
                        format,
                        three_d: bool| {
            let module = device.create_shader_module(wgpu::ShaderModuleDescriptor {
                label: Some(label),
                source: wgpu::ShaderSource::Wgsl(source.into()),
            });
            let layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
                label: Some(label),
                bind_group_layouts: &layouts.map(Some),
                immediate_size: 0,
            });
            device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
                label: Some(label),
                layout: Some(&layout),
                vertex: wgpu::VertexState {
                    module: &module,
                    entry_point: Some("vs_main"),
                    compilation_options: Default::default(),
                    buffers,
                },
                primitive: wgpu::PrimitiveState::default(),
                depth_stencil: three_d.then(|| wgpu::DepthStencilState {
                    format: DEPTH,
                    depth_write_enabled: Some(true),
                    depth_compare: Some(wgpu::CompareFunction::Less),
                    stencil: Default::default(),
                    bias: Default::default(),
                }),
                multisample: wgpu::MultisampleState {
                    count: if three_d { SAMPLES } else { 1 },
                    ..Default::default()
                },
                fragment: Some(wgpu::FragmentState {
                    module: &module,
                    entry_point: Some("fs_main"),
                    compilation_options: Default::default(),
                    targets: &[Some(wgpu::ColorTargetState {
                        format,
                        blend: None,
                        write_mask: wgpu::ColorWrites::ALL,
                    })],
                }),
                multiview_mask: None,
                cache: None,
            })
        };
        let draw = pipeline(
            "model",
            include_str!("shaders/model.wgsl"),
            [&view_layout, &part_layout],
            &[Some(wgpu::VertexBufferLayout {
                array_stride: size_of::<ModelVertex>() as u64,
                step_mode: wgpu::VertexStepMode::Vertex,
                attributes: &wgpu::vertex_attr_array![0 => Float32x3, 1 => Float32x3],
            })],
            COLOR,
            true,
        );
        let place = pipeline(
            "model place",
            include_str!("shaders/model_place.wgsl"),
            [&place_layout, bindings.layout()],
            &[],
            MODEL_OUTPUT_FORMAT,
            false,
        );
        let clear = crate::upload_texture(
            gpu,
            "no background",
            1,
            1,
            wgpu::TextureFormat::Rgba8Unorm,
            &[0; 4],
        );
        Arc::new(Self {
            nothing: bindings.create(gpu, &clear.create_view(&Default::default())),
            sampler: device.create_sampler(&wgpu::SamplerDescriptor {
                label: Some("model"),
                mag_filter: wgpu::FilterMode::Linear,
                min_filter: wgpu::FilterMode::Linear,
                ..Default::default()
            }),
            view_layout,
            part_layout,
            place_layout,
            draw,
            place,
        })
    }
}

#[derive(Debug)]
struct Targets {
    size: u32,
    color: wgpu::TextureView,
    depth: wgpu::TextureView,
    resolved: wgpu::TextureView,
    place: wgpu::BindGroup,
}

/// Uniforms for `count` parts.
#[derive(Debug)]
struct Parts {
    buffer: wgpu::Buffer,
    binding: wgpu::BindGroup,
    count: usize,
    bytes: Vec<u8>,
}

/// What one avatar draws with.
#[derive(Debug)]
pub struct ModelScene {
    renderer: Arc<ModelRenderer>,
    view: wgpu::Buffer,
    view_binding: wgpu::BindGroup,
    rect: wgpu::Buffer,
    stride: usize,
    parts: Option<Parts>,
    targets: Option<Targets>,
}

impl ModelScene {
    pub fn new(gpu: &GpuContext, renderer: Arc<ModelRenderer>) -> Self {
        let buffer = |label, size: usize| {
            gpu.device.create_buffer(&wgpu::BufferDescriptor {
                label: Some(label),
                size: size as u64,
                usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
                mapped_at_creation: false,
            })
        };
        let view = buffer("model view", size_of::<ViewUniform>());
        let align = gpu.device.limits().min_uniform_buffer_offset_alignment as usize;
        Self {
            view_binding: gpu.device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some("model view"),
                layout: &renderer.view_layout,
                entries: &[wgpu::BindGroupEntry {
                    binding: 0,
                    resource: view.as_entire_binding(),
                }],
            }),
            view,
            rect: buffer("model place", 16),
            stride: size_of::<PartUniform>().next_multiple_of(align),
            parts: None,
            targets: None,
            renderer,
        }
    }

    fn set_parts(&mut self, gpu: &GpuContext, states: &[PartState]) {
        if self.parts.as_ref().is_none_or(|p| p.count < states.len()) {
            let bytes = vec![0; self.stride * states.len()];
            let buffer = gpu.device.create_buffer(&wgpu::BufferDescriptor {
                label: Some("model parts"),
                size: bytes.len() as u64,
                usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
                mapped_at_creation: false,
            });
            let binding = gpu.device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some("model parts"),
                layout: &self.renderer.part_layout,
                entries: &[wgpu::BindGroupEntry {
                    binding: 0,
                    resource: wgpu::BindingResource::Buffer(wgpu::BufferBinding {
                        buffer: &buffer,
                        offset: 0,
                        size: wgpu::BufferSize::new(size_of::<PartUniform>() as u64),
                    }),
                }],
            });
            self.parts = Some(Parts {
                buffer,
                binding,
                count: states.len(),
                bytes,
            });
        }
        if let Some(parts) = &mut self.parts {
            for (chunk, state) in parts.bytes.chunks_mut(self.stride).zip(states) {
                let uniform = PartUniform::new(state);
                chunk[..size_of::<PartUniform>()].copy_from_slice(bytemuck::bytes_of(&uniform));
            }
            gpu.queue.write_buffer(&parts.buffer, 0, &parts.bytes);
        }
    }

    fn set_size(&mut self, gpu: &GpuContext, wanted: u32) {
        let last = SIZES[SIZES.len() - 1];
        let size = SIZES.into_iter().find(|s| *s >= wanted).unwrap_or(last);
        if self.targets.as_ref().is_some_and(|t| t.size == size) {
            return;
        }
        let texture = |label, format, sample_count, usage| {
            gpu.device
                .create_texture(&wgpu::TextureDescriptor {
                    label: Some(label),
                    size: wgpu::Extent3d {
                        width: size,
                        height: size,
                        depth_or_array_layers: 1,
                    },
                    mip_level_count: 1,
                    sample_count,
                    dimension: wgpu::TextureDimension::D2,
                    format,
                    usage: wgpu::TextureUsages::RENDER_ATTACHMENT | usage,
                    view_formats: &[],
                })
                .create_view(&Default::default())
        };
        let none = wgpu::TextureUsages::empty();
        let resolved = texture(
            "model picture",
            COLOR,
            1,
            wgpu::TextureUsages::TEXTURE_BINDING,
        );
        let place = gpu.device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("model place"),
            layout: &self.renderer.place_layout,
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: self.rect.as_entire_binding(),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: wgpu::BindingResource::TextureView(&resolved),
                },
                wgpu::BindGroupEntry {
                    binding: 2,
                    resource: wgpu::BindingResource::Sampler(&self.renderer.sampler),
                },
            ],
        });
        self.targets = Some(Targets {
            size,
            color: texture("model color", COLOR, SAMPLES, none),
            depth: texture("model depth", DEPTH, SAMPLES, none),
            resolved,
            place,
        });
    }

    /// Draws `model` with one state per part, about `pixels` large. `eye` is the camera position in
    /// the same space the part transforms lead to.
    pub fn draw(
        &mut self,
        gpu: &GpuContext,
        encoder: &mut wgpu::CommandEncoder,
        model: &Model,
        states: &[PartState],
        (view_proj, eye): (Mat4, Vec3),
        pixels: f32,
    ) {
        self.set_size(gpu, pixels.clamp(1.0, 1e5).ceil() as u32);
        self.set_parts(gpu, states);
        let uniform = ViewUniform {
            view_proj: view_proj.to_cols_array_2d(),
            eye: eye.extend(1.0).to_array(),
        };
        gpu.queue
            .write_buffer(&self.view, 0, bytemuck::bytes_of(&uniform));
        let (Some(targets), Some(parts)) = (&self.targets, &self.parts) else {
            return;
        };
        let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some("model"),
            color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                view: &targets.color,
                depth_slice: None,
                resolve_target: Some(&targets.resolved),
                ops: wgpu::Operations {
                    load: wgpu::LoadOp::Clear(wgpu::Color::TRANSPARENT),
                    store: wgpu::StoreOp::Discard,
                },
            })],
            depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
                view: &targets.depth,
                depth_ops: Some(wgpu::Operations {
                    load: wgpu::LoadOp::Clear(1.0),
                    store: wgpu::StoreOp::Discard,
                }),
                stencil_ops: None,
            }),
            timestamp_writes: None,
            occlusion_query_set: None,
            multiview_mask: None,
        });
        pass.set_pipeline(&self.renderer.draw);
        pass.set_bind_group(0, &self.view_binding, &[]);
        pass.set_vertex_buffer(0, model.vertices.slice(..));
        pass.set_index_buffer(model.indices.slice(..), wgpu::IndexFormat::Uint32);
        for (i, (first, count, base)) in model.parts.iter().take(states.len()).enumerate() {
            pass.set_bind_group(1, &parts.binding, &[(i * self.stride) as u32]);
            pass.draw_indexed(*first..first + count, *base, 0..1);
        }
    }

    /// Writes the last drawn model to `output` ([`MODEL_OUTPUT_FORMAT`]) at `rect` (x, y, width and
    /// height as shares of the output), over `background` or on transparent.
    pub fn place(
        &self,
        gpu: &GpuContext,
        encoder: &mut wgpu::CommandEncoder,
        background: Option<&wgpu::BindGroup>,
        rect: [f32; 4],
        output: &wgpu::TextureView,
    ) {
        let Some(targets) = &self.targets else { return };
        gpu.queue
            .write_buffer(&self.rect, 0, bytemuck::cast_slice(&rect));
        let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some("model place"),
            color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                view: output,
                depth_slice: None,
                resolve_target: None,
                ops: wgpu::Operations {
                    load: wgpu::LoadOp::Clear(wgpu::Color::TRANSPARENT),
                    store: wgpu::StoreOp::Store,
                },
            })],
            depth_stencil_attachment: None,
            timestamp_writes: None,
            occlusion_query_set: None,
            multiview_mask: None,
        });
        pass.set_pipeline(&self.renderer.place);
        pass.set_bind_group(0, &targets.place, &[]);
        pass.set_bind_group(1, background.unwrap_or(&self.renderer.nothing), &[]);
        pass.draw(0..3, 0..1);
    }
}
