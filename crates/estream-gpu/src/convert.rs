//! Output format conversion from the linear canvas (preview sRGB, encoder NV12).

use crate::{CANVAS_FORMAT, GpuContext};
use std::sync::Arc;

/// Storage format of preview textures. Stored as plain `Rgba8Unorm` holding sRGB-encoded
/// values, so UI toolkits that sample without sRGB decoding (e.g. Slint) show correct colors.
pub const PREVIEW_FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Rgba8Unorm;
/// View format used to render into preview textures (hardware performs the sRGB encode).
pub const PREVIEW_VIEW_FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Rgba8UnormSrgb;

/// Creates a preview texture: `Rgba8Unorm` storage, renderable through an sRGB view.
pub fn create_preview_texture(gpu: &GpuContext, width: u32, height: u32) -> wgpu::Texture {
    gpu.device.create_texture(&wgpu::TextureDescriptor {
        label: Some("preview"),
        size: wgpu::Extent3d {
            width: width.max(1),
            height: height.max(1),
            depth_or_array_layers: 1,
        },
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format: PREVIEW_FORMAT,
        // COPY_DST: the studio copies pictures into preview-sized textures (scene thumbnails).
        usage: wgpu::TextureUsages::RENDER_ATTACHMENT
            | wgpu::TextureUsages::TEXTURE_BINDING
            | wgpu::TextureUsages::COPY_SRC
            | wgpu::TextureUsages::COPY_DST,
        view_formats: &[PREVIEW_VIEW_FORMAT],
    })
}

/// The view to pass to [`OutputConverter::to_srgb`] for a preview texture.
pub fn preview_target_view(texture: &wgpu::Texture) -> wgpu::TextureView {
    texture.create_view(&wgpu::TextureViewDescriptor {
        format: Some(PREVIEW_VIEW_FORMAT),
        ..Default::default()
    })
}

/// NV12 output as two planes: Y (`R8Unorm`, full size) and interleaved CbCr (`Rg8Unorm`, half size).
#[derive(Debug)]
pub struct Nv12Target {
    pub y: wgpu::Texture,
    pub uv: wgpu::Texture,
    y_view: wgpu::TextureView,
    uv_view: wgpu::TextureView,
}

impl Nv12Target {
    /// `width` and `height` must be even.
    pub fn new(gpu: &GpuContext, width: u32, height: u32) -> Self {
        debug_assert!(
            width.is_multiple_of(2) && height.is_multiple_of(2),
            "NV12 requires even dimensions"
        );
        let y = gpu.create_render_texture("nv12 y", width, height, wgpu::TextureFormat::R8Unorm);
        let uv = gpu.create_render_texture(
            "nv12 uv",
            width / 2,
            height / 2,
            wgpu::TextureFormat::Rg8Unorm,
        );
        Self {
            y_view: y.create_view(&Default::default()),
            uv_view: uv.create_view(&Default::default()),
            y,
            uv,
        }
    }

    /// Wraps planes created elsewhere (e.g. shared with another API): `y` is `R8Unorm` at
    /// full size, `uv` is `Rg8Unorm` at half size, both renderable.
    pub fn from_planes(y: wgpu::Texture, uv: wgpu::Texture) -> Self {
        debug_assert_eq!(y.format(), wgpu::TextureFormat::R8Unorm);
        debug_assert_eq!(uv.format(), wgpu::TextureFormat::Rg8Unorm);
        Self {
            y_view: y.create_view(&Default::default()),
            uv_view: uv.create_view(&Default::default()),
            y,
            uv,
        }
    }
}

/// What a conversion reads: a canvas texture ([`OutputConverter::create_input`]) or one
/// source frame over the canvas background ([`OutputConverter::create_source_input`]).
/// Create once per texture and reuse.
#[derive(Debug)]
pub struct ConvertInput {
    group: wgpu::BindGroup,
    /// The source input's background (`None` for a canvas).
    params: Option<(wgpu::Buffer, [f32; 4])>,
}

/// The `Input` uniform of `convert.wgsl`: background (premultiplied, linear), straight flag.
fn input_params(background: [f32; 4], straight: bool) -> Vec<u8> {
    let mut v = background.to_vec();
    v.extend([if straight { 1.0 } else { 0.0 }, 0.0, 0.0, 0.0]);
    v.iter().flat_map(|f| f.to_le_bytes()).collect()
}

#[derive(Debug)]
pub struct OutputConverter {
    layout: wgpu::BindGroupLayout,
    /// The `Input` uniform shared by every canvas input.
    canvas_params: wgpu::Buffer,
    srgb: wgpu::RenderPipeline,
    y: wgpu::RenderPipeline,
    uv: wgpu::RenderPipeline,
    /// Y plane and preview in one pass.
    y_srgb: wgpu::RenderPipeline,
    scale_layout: wgpu::BindGroupLayout,
    y_scaled: wgpu::RenderPipeline,
    uv_scaled: wgpu::RenderPipeline,
}

/// The size ratio for converting a canvas into smaller NV12 planes; create once per
/// (canvas size, output size) and reuse.
#[derive(Debug)]
pub struct ConvertScale(wgpu::BindGroup);

impl OutputConverter {
    pub fn new(gpu: &GpuContext) -> Arc<Self> {
        let device = &gpu.device;
        let shader = device.create_shader_module(wgpu::include_wgsl!("shaders/convert.wgsl"));
        let layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("convert"),
            entries: &[
                wgpu::BindGroupLayoutEntry {
                    binding: 0,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Float { filterable: false },
                        view_dimension: wgpu::TextureViewDimension::D2,
                        multisampled: false,
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 1,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Buffer {
                        ty: wgpu::BufferBindingType::Uniform,
                        has_dynamic_offset: false,
                        min_binding_size: None,
                    },
                    count: None,
                },
            ],
        });
        let canvas_params = params_buffer(gpu, &input_params([0.0; 4], false));
        let pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("convert"),
            bind_group_layouts: &[Some(&layout)],
            immediate_size: 0,
        });
        let scale_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("convert scale"),
            entries: &[wgpu::BindGroupLayoutEntry {
                binding: 0,
                visibility: wgpu::ShaderStages::FRAGMENT,
                ty: wgpu::BindingType::Buffer {
                    ty: wgpu::BufferBindingType::Uniform,
                    has_dynamic_offset: false,
                    min_binding_size: None,
                },
                count: None,
            }],
        });
        let scaled_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("convert scaled"),
            bind_group_layouts: &[Some(&layout), Some(&scale_layout)],
            immediate_size: 0,
        });
        let make_with = |entry: &str, format, layout: &wgpu::PipelineLayout| {
            device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
                label: Some(entry),
                layout: Some(layout),
                vertex: wgpu::VertexState {
                    module: &shader,
                    entry_point: Some("vs_fullscreen"),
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
        let make = |entry: &str, format| make_with(entry, format, &pipeline_layout);
        let y_srgb = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("fs_y_srgb"),
            layout: Some(&pipeline_layout),
            vertex: wgpu::VertexState {
                module: &shader,
                entry_point: Some("vs_fullscreen"),
                compilation_options: Default::default(),
                buffers: &[],
            },
            primitive: Default::default(),
            depth_stencil: None,
            multisample: Default::default(),
            fragment: Some(wgpu::FragmentState {
                module: &shader,
                entry_point: Some("fs_y_srgb"),
                compilation_options: Default::default(),
                targets: &[
                    Some(wgpu::TextureFormat::R8Unorm.into()),
                    Some(PREVIEW_VIEW_FORMAT.into()),
                ],
            }),
            multiview_mask: None,
            cache: None,
        });
        Arc::new(Self {
            y_scaled: make_with("fs_y_scaled", wgpu::TextureFormat::R8Unorm, &scaled_layout),
            uv_scaled: make_with(
                "fs_uv_scaled",
                wgpu::TextureFormat::Rg8Unorm,
                &scaled_layout,
            ),
            scale_layout,
            srgb: make("fs_srgb", PREVIEW_VIEW_FORMAT),
            y: make("fs_y", wgpu::TextureFormat::R8Unorm),
            uv: make("fs_uv", wgpu::TextureFormat::Rg8Unorm),
            y_srgb,
            canvas_params,
            layout,
        })
    }

    pub fn create_input(&self, gpu: &GpuContext, canvas: &wgpu::TextureView) -> ConvertInput {
        debug_assert_eq!(canvas.texture().format(), CANVAS_FORMAT);
        ConvertInput {
            group: self.input_group(gpu, canvas, &self.canvas_params),
            params: None,
        }
    }

    /// An input that reads one source frame (straight alpha, linear when loaded, at the size
    /// of the canvas) drawn over `background` (premultiplied, linear), as the compositor would
    /// draw it alone at full size: conversions then skip the composite.
    pub fn create_source_input(
        &self,
        gpu: &GpuContext,
        source: &wgpu::TextureView,
        background: [f32; 4],
    ) -> ConvertInput {
        let buffer = params_buffer(gpu, &input_params(background, true));
        ConvertInput {
            group: self.input_group(gpu, source, &buffer),
            params: Some((buffer, background)),
        }
    }

    /// Changes a source input's background.
    pub fn set_background(&self, gpu: &GpuContext, input: &mut ConvertInput, background: [f32; 4]) {
        if let Some((buffer, current)) = &mut input.params
            && *current != background
        {
            gpu.queue
                .write_buffer(buffer, 0, &input_params(background, true));
            *current = background;
        }
    }

    fn input_group(
        &self,
        gpu: &GpuContext,
        view: &wgpu::TextureView,
        params: &wgpu::Buffer,
    ) -> wgpu::BindGroup {
        gpu.device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("convert input"),
            layout: &self.layout,
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: wgpu::BindingResource::TextureView(view),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: params.as_entire_binding(),
                },
            ],
        })
    }

    /// Writes the canvas into a same-size preview texture via [`preview_target_view`].
    pub fn to_srgb(
        &self,
        encoder: &mut wgpu::CommandEncoder,
        input: &ConvertInput,
        target: &wgpu::TextureView,
    ) {
        Self::pass(encoder, &self.srgb, input, target);
    }

    /// Writes the canvas into NV12 planes (BT.709, limited range).
    pub fn to_nv12(
        &self,
        encoder: &mut wgpu::CommandEncoder,
        input: &ConvertInput,
        target: &Nv12Target,
    ) {
        Self::pass(encoder, &self.y, input, &target.y_view);
        Self::pass(encoder, &self.uv, input, &target.uv_view);
    }

    /// [`Self::to_nv12`] and [`Self::to_srgb`] together: the Y plane and the same-size preview
    /// come from one read of the canvas. The result is identical to the two calls.
    pub fn to_nv12_and_srgb(
        &self,
        encoder: &mut wgpu::CommandEncoder,
        input: &ConvertInput,
        target: &Nv12Target,
        preview: &wgpu::TextureView,
    ) {
        let attachment = |view| {
            Some(wgpu::RenderPassColorAttachment {
                view,
                depth_slice: None,
                resolve_target: None,
                ops: wgpu::Operations {
                    load: wgpu::LoadOp::Clear(wgpu::Color::BLACK),
                    store: wgpu::StoreOp::Store,
                },
            })
        };
        {
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("convert y + preview"),
                color_attachments: &[attachment(&target.y_view), attachment(preview)],
                depth_stencil_attachment: None,
                timestamp_writes: None,
                occlusion_query_set: None,
                multiview_mask: None,
            });
            pass.set_pipeline(&self.y_srgb);
            pass.set_bind_group(0, &input.group, &[]);
            pass.draw(0..3, 0..1);
        }
        Self::pass(encoder, &self.uv, input, &target.uv_view);
    }

    /// The ratio for converting a `from`-sized canvas into `to`-sized NV12 planes.
    pub fn create_scale(&self, gpu: &GpuContext, from: (u32, u32), to: (u32, u32)) -> ConvertScale {
        let ratio = [
            from.0 as f32 / to.0.max(1) as f32,
            from.1 as f32 / to.1.max(1) as f32,
            0.0,
            0.0,
        ];
        let bytes: Vec<u8> = ratio.iter().flat_map(|v| v.to_le_bytes()).collect();
        let buffer = gpu.device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("convert scale"),
            size: bytes.len() as u64,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        gpu.queue.write_buffer(&buffer, 0, &bytes);
        ConvertScale(gpu.device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("convert scale"),
            layout: &self.scale_layout,
            entries: &[wgpu::BindGroupEntry {
                binding: 0,
                resource: buffer.as_entire_binding(),
            }],
        }))
    }

    /// Writes the canvas into NV12 planes of another size (each pixel the area average, in
    /// linear light, of the canvas pixels it covers), with a ratio from
    /// [`OutputConverter::create_scale`].
    pub fn to_nv12_scaled(
        &self,
        encoder: &mut wgpu::CommandEncoder,
        input: &ConvertInput,
        scale: &ConvertScale,
        target: &Nv12Target,
    ) {
        Self::pass_with(encoder, &self.y_scaled, input, Some(scale), &target.y_view);
        Self::pass_with(
            encoder,
            &self.uv_scaled,
            input,
            Some(scale),
            &target.uv_view,
        );
    }

    fn pass(
        encoder: &mut wgpu::CommandEncoder,
        pipeline: &wgpu::RenderPipeline,
        input: &ConvertInput,
        target: &wgpu::TextureView,
    ) {
        Self::pass_with(encoder, pipeline, input, None, target);
    }

    fn pass_with(
        encoder: &mut wgpu::CommandEncoder,
        pipeline: &wgpu::RenderPipeline,
        input: &ConvertInput,
        scale: Option<&ConvertScale>,
        target: &wgpu::TextureView,
    ) {
        let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some("convert"),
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
        pass.set_pipeline(pipeline);
        pass.set_bind_group(0, &input.group, &[]);
        if let Some(scale) = scale {
            pass.set_bind_group(1, &scale.0, &[]);
        }
        pass.draw(0..3, 0..1);
    }
}

fn params_buffer(gpu: &GpuContext, bytes: &[u8]) -> wgpu::Buffer {
    let buffer = gpu.device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("convert input"),
        size: bytes.len() as u64,
        usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
        mapped_at_creation: false,
    });
    gpu.queue.write_buffer(&buffer, 0, bytes);
    buffer
}
