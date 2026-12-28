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
    pub uv: [f32; 2],
    /// 0 moves with its part, 1 with the body ([`ModelView::body`]), in between with both.
    pub lag: f32,
}

/// Shading like a drawing: lit, in shadow, and a clean edge between.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Toon {
    /// Color in the shadow, instead of the material's.
    pub shade: [f32; 3],
    /// Moves the edge of the shadow (-1 to 1); above 0 more is lit.
    pub shift: f32,
    /// How hard the edge is (0-1).
    pub hard: f32,
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum Alpha {
    #[default]
    Opaque,
    /// Shown where the picture's alpha is at least this.
    Cut(f32),
    /// Mixed with what was drawn before. `true` also hides what is drawn behind it later.
    Blend(bool),
}

/// A picture on parts, sRGB with straight alpha.
#[derive(Clone, Debug)]
pub struct ModelPicture {
    pub width: u32,
    pub height: u32,
    pub rgba: Vec<u8>,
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
    /// Shaded like a drawing. The values above, except color and glow, don't count then.
    pub toon: Option<Toon>,
    pub alpha: Alpha,
    pub opacity: f32,
    /// Index of the picture that `color` tints.
    pub picture: Option<usize>,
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
            toon: None,
            alpha: Alpha::Opaque,
            opacity: 1.0,
            picture: None,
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
    pictures: Vec<wgpu::BindGroup>,
}

/// Half the size, for showing a picture small without flicker.
fn halved(p: &ModelPicture) -> ModelPicture {
    let (width, height) = ((p.width / 2).max(1), (p.height / 2).max(1));
    let mut rgba = Vec::with_capacity((width * height * 4) as usize);
    for y in 0..height {
        for x in 0..width {
            let mut sum = [0u32; 4];
            for (dx, dy) in [(0, 0), (1, 0), (0, 1), (1, 1)] {
                let (sx, sy) = (
                    (x * 2 + dx).min(p.width - 1),
                    (y * 2 + dy).min(p.height - 1),
                );
                let i = ((sy * p.width + sx) * 4) as usize;
                let a = u32::from(p.rgba[i + 3]);
                // Clear pixels don't lend their color to the ones next to them.
                for (s, c) in sum.iter_mut().zip(&p.rgba[i..i + 3]) {
                    *s += u32::from(*c) * (a + 1);
                }
                sum[3] += a;
            }
            let weight = sum[3] + 4;
            rgba.extend(sum[..3].iter().map(|s| (s / weight) as u8));
            rgba.push((sum[3] / 4) as u8);
        }
    }
    ModelPicture {
        width,
        height,
        rgba,
    }
}

fn upload_picture(gpu: &GpuContext, renderer: &ModelRenderer, p: &ModelPicture) -> wgpu::BindGroup {
    let levels = p.width.max(p.height).max(1).ilog2() + 1;
    let texture = gpu.device.create_texture(&wgpu::TextureDescriptor {
        label: Some("model skin"),
        size: wgpu::Extent3d {
            width: p.width,
            height: p.height,
            depth_or_array_layers: 1,
        },
        mip_level_count: levels,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format: wgpu::TextureFormat::Rgba8UnormSrgb,
        usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
        view_formats: &[],
    });
    let mut small;
    let mut level = p;
    for mip_level in 0..levels {
        gpu.queue.write_texture(
            wgpu::TexelCopyTextureInfo {
                mip_level,
                ..texture.as_image_copy()
            },
            &level.rgba,
            wgpu::TexelCopyBufferLayout {
                offset: 0,
                bytes_per_row: Some(level.width * 4),
                rows_per_image: Some(level.height),
            },
            wgpu::Extent3d {
                width: level.width,
                height: level.height,
                depth_or_array_layers: 1,
            },
        );
        small = halved(level);
        level = &small;
    }
    renderer.bind_picture(gpu, &texture.create_view(&Default::default()))
}

impl Model {
    /// Uploads the parts. Indices past a part's vertices are dropped with their triangle, and
    /// pictures without the pixels they claim become white.
    pub fn new(
        gpu: &GpuContext,
        renderer: &ModelRenderer,
        meshes: &[MeshData],
        pictures: &[ModelPicture],
    ) -> Self {
        let white = ModelPicture {
            width: 1,
            height: 1,
            rgba: vec![255; 4],
        };
        let most = gpu.device.limits().max_texture_dimension_2d;
        let sound = |p: &&ModelPicture| {
            (1..=most).contains(&p.width)
                && (1..=most).contains(&p.height)
                && p.rgba.len() == p.width as usize * p.height as usize * 4
        };
        let pictures = pictures
            .iter()
            .map(|p| upload_picture(gpu, renderer, Some(p).filter(sound).unwrap_or(&white)))
            .collect();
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
            pictures,
        }
    }

    /// Where part `i` starts among all the vertices.
    pub fn first_vertex(&self, i: usize) -> usize {
        self.parts.get(i).map_or(0, |p| p.2 as usize)
    }
}

/// How the whole model is seen.
#[derive(Clone, Copy, Debug)]
pub struct ModelView {
    pub view_proj: Mat4,
    /// Camera position in the space the part transforms lead to.
    pub eye: Vec3,
    /// Where vertices go that don't move with their part ([`ModelVertex::lag`]).
    pub body: Mat4,
    /// Leaves out everything that moves more with the body than with its part.
    pub head_only: bool,
    /// Height in the model below which it fades out, and over what distance.
    pub fade: Option<(f32, f32)>,
}

impl From<(Mat4, Vec3)> for ModelView {
    fn from((view_proj, eye): (Mat4, Vec3)) -> Self {
        Self {
            view_proj,
            eye,
            body: Mat4::IDENTITY,
            head_only: false,
            fade: None,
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
    pub hidden: bool,
}

#[repr(C)]
#[derive(Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
struct ViewUniform {
    view_proj: [[f32; 4]; 4],
    eye: [f32; 4],
    body: [[f32; 4]; 4],
    options: [f32; 4],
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
    shade: [f32; 4],
    toon: [f32; 4],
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
            shade: m.toon.map_or([0.0; 4], |t| with(t.shade, t.shift)),
            toon: [
                f32::from(u8::from(m.toon.is_some())),
                m.toon.map_or(0.0, |t| t.hard.clamp(0.0, 1.0)),
                m.opacity,
                match m.alpha {
                    Alpha::Opaque => 0.0,
                    Alpha::Cut(at) => at.max(0.001),
                    Alpha::Blend(_) => -1.0,
                },
            ],
        }
    }
}

/// Pipelines for drawing models, shared by every avatar.
#[derive(Debug)]
pub struct ModelRenderer {
    view_layout: wgpu::BindGroupLayout,
    part_layout: wgpu::BindGroupLayout,
    place_layout: wgpu::BindGroupLayout,
    picture_layout: wgpu::BindGroupLayout,
    /// For opaque parts, and for see-through ones that do and don't hide what comes later.
    draw: [wgpu::RenderPipeline; 3],
    place: wgpu::RenderPipeline,
    sampler: wgpu::Sampler,
    picture_sampler: wgpu::Sampler,
    /// For parts without a picture.
    white: wgpu::BindGroup,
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
        let texture_entry = |binding| wgpu::BindGroupLayoutEntry {
            binding,
            visibility: wgpu::ShaderStages::FRAGMENT,
            ty: wgpu::BindingType::Texture {
                sample_type: wgpu::TextureSampleType::Float { filterable: true },
                view_dimension: wgpu::TextureViewDimension::D2,
                multisampled: false,
            },
            count: None,
        };
        let sampler_entry = |binding| wgpu::BindGroupLayoutEntry {
            binding,
            visibility: wgpu::ShaderStages::FRAGMENT,
            ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
            count: None,
        };
        let place_layout = layout(
            "model place",
            &[
                uniform_entry(0, 16, false),
                texture_entry(1),
                sampler_entry(2),
            ],
        );
        let picture_layout = layout("model skin", &[texture_entry(0), sampler_entry(1)]);
        let pipeline = |label,
                        source: &str,
                        layouts: &[&wgpu::BindGroupLayout],
                        buffers: &[Option<wgpu::VertexBufferLayout<'_>>],
                        format,
                        // For 3D: mixes with what is there, and hides what comes later.
                        three_d: Option<(bool, bool)>| {
            let module = device.create_shader_module(wgpu::ShaderModuleDescriptor {
                label: Some(label),
                source: wgpu::ShaderSource::Wgsl(source.into()),
            });
            let layouts: Vec<_> = layouts.iter().copied().map(Some).collect();
            let layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
                label: Some(label),
                bind_group_layouts: &layouts,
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
                depth_stencil: three_d.map(|(_, hides)| wgpu::DepthStencilState {
                    format: DEPTH,
                    depth_write_enabled: Some(hides),
                    depth_compare: Some(wgpu::CompareFunction::Less),
                    stencil: Default::default(),
                    bias: Default::default(),
                }),
                multisample: wgpu::MultisampleState {
                    count: if three_d.is_some() { SAMPLES } else { 1 },
                    ..Default::default()
                },
                fragment: Some(wgpu::FragmentState {
                    module: &module,
                    entry_point: Some("fs_main"),
                    compilation_options: Default::default(),
                    targets: &[Some(wgpu::ColorTargetState {
                        format,
                        blend: three_d
                            .filter(|(mixes, _)| *mixes)
                            .map(|_| wgpu::BlendState::PREMULTIPLIED_ALPHA_BLENDING),
                        write_mask: wgpu::ColorWrites::ALL,
                    })],
                }),
                multiview_mask: None,
                cache: None,
            })
        };
        let draw = [(false, true), (true, true), (true, false)].map(|how| {
            pipeline(
                "model",
                include_str!("shaders/model.wgsl"),
                &[&view_layout, &part_layout, &picture_layout],
                &[Some(wgpu::VertexBufferLayout {
                    array_stride: size_of::<ModelVertex>() as u64,
                    step_mode: wgpu::VertexStepMode::Vertex,
                    attributes: &wgpu::vertex_attr_array![
                        0 => Float32x3, 1 => Float32x3, 2 => Float32x2, 3 => Float32
                    ],
                })],
                COLOR,
                Some(how),
            )
        });
        let place = pipeline(
            "model place",
            include_str!("shaders/model_place.wgsl"),
            &[&place_layout, bindings.layout()],
            &[],
            MODEL_OUTPUT_FORMAT,
            None,
        );
        let clear = crate::upload_texture(
            gpu,
            "no background",
            1,
            1,
            wgpu::TextureFormat::Rgba8Unorm,
            &[0; 4],
        );
        let picture_sampler = device.create_sampler(&wgpu::SamplerDescriptor {
            label: Some("model skin"),
            address_mode_u: wgpu::AddressMode::Repeat,
            address_mode_v: wgpu::AddressMode::Repeat,
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            mipmap_filter: wgpu::MipmapFilterMode::Linear,
            ..Default::default()
        });
        let white = crate::upload_texture(
            gpu,
            "no skin",
            1,
            1,
            wgpu::TextureFormat::Rgba8Unorm,
            &[255; 4],
        );
        Arc::new(Self {
            white: bind_picture(
                gpu,
                &picture_layout,
                &picture_sampler,
                &white.create_view(&Default::default()),
            ),
            picture_layout,
            picture_sampler,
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

    fn bind_picture(&self, gpu: &GpuContext, view: &wgpu::TextureView) -> wgpu::BindGroup {
        bind_picture(gpu, &self.picture_layout, &self.picture_sampler, view)
    }
}

fn bind_picture(
    gpu: &GpuContext,
    layout: &wgpu::BindGroupLayout,
    sampler: &wgpu::Sampler,
    view: &wgpu::TextureView,
) -> wgpu::BindGroup {
    gpu.device.create_bind_group(&wgpu::BindGroupDescriptor {
        label: Some("model skin"),
        layout,
        entries: &[
            wgpu::BindGroupEntry {
                binding: 0,
                resource: wgpu::BindingResource::TextureView(view),
            },
            wgpu::BindGroupEntry {
                binding: 1,
                resource: wgpu::BindingResource::Sampler(sampler),
            },
        ],
    })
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
    /// Vertices with this frame's face, and which of the model's they replace.
    changed: Option<(wgpu::Buffer, std::ops::Range<usize>)>,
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
            changed: None,
            renderer,
        }
    }

    /// Draws `vertices` in place of the model's own ones from `first` on. They must be those of
    /// whole parts. None: the model as it is.
    pub fn change_vertices(&mut self, gpu: &GpuContext, first: usize, vertices: &[ModelVertex]) {
        if vertices.is_empty() {
            self.changed = None;
            return;
        }
        let range = first..first + vertices.len();
        let bytes: &[u8] = bytemuck::cast_slice(vertices);
        match &mut self.changed {
            Some((buffer, r)) if r.len() == range.len() => {
                gpu.queue.write_buffer(buffer, 0, bytes);
                *r = range;
            }
            changed => {
                let buffer = gpu
                    .device
                    .create_buffer_init(&wgpu::util::BufferInitDescriptor {
                        label: Some("model face"),
                        contents: bytes,
                        usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
                    });
                *changed = Some((buffer, range));
            }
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

    /// Draws `model` with one state per part, in that order, about `pixels` large.
    pub fn draw(
        &mut self,
        gpu: &GpuContext,
        encoder: &mut wgpu::CommandEncoder,
        model: &Model,
        states: &[PartState],
        view: impl Into<ModelView>,
        pixels: f32,
    ) {
        self.set_size(gpu, pixels.clamp(1.0, 1e5).ceil() as u32);
        self.set_parts(gpu, states);
        let view = view.into();
        let uniform = ViewUniform {
            view_proj: view.view_proj.to_cols_array_2d(),
            eye: view.eye.extend(1.0).to_array(),
            body: view.body.to_cols_array_2d(),
            options: [
                view.fade.map_or(-1e9, |f| f.0),
                view.fade.map_or(1.0, |f| f.1.max(1e-3)),
                f32::from(u8::from(view.head_only)),
                0.0,
            ],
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
        pass.set_bind_group(0, &self.view_binding, &[]);
        pass.set_index_buffer(model.indices.slice(..), wgpu::IndexFormat::Uint32);
        for (i, ((first, count, base), state)) in model.parts.iter().zip(states).enumerate() {
            if state.hidden || *count == 0 {
                continue;
            }
            let changed = self.changed.as_ref();
            let base = match changed.filter(|(_, r)| r.contains(&(*base as usize))) {
                Some((buffer, r)) => {
                    pass.set_vertex_buffer(0, buffer.slice(..));
                    base - r.start as i32
                }
                None => {
                    pass.set_vertex_buffer(0, model.vertices.slice(..));
                    *base
                }
            };
            let material = &state.material;
            pass.set_pipeline(match material.alpha {
                Alpha::Opaque | Alpha::Cut(_) => &self.renderer.draw[0],
                Alpha::Blend(true) => &self.renderer.draw[1],
                Alpha::Blend(false) => &self.renderer.draw[2],
            });
            let picture = material.picture.and_then(|p| model.pictures.get(p));
            pass.set_bind_group(2, picture.unwrap_or(&self.renderer.white), &[]);
            pass.set_bind_group(1, &parts.binding, &[(i * self.stride) as u32]);
            pass.draw_indexed(*first..first + count, base, 0..1);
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
