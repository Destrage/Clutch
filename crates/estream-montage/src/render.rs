//! Drawing a montage frame on the GPU. Preview and export use the same [`Renderer`], so what
//! you see while editing is what gets exported.
//!
//! Each frame takes up to three passes:
//! 1. **Video:** the segment's source frame (decoded, uploaded and color converted), framed
//!    into the output format (zoomed to fill, fitted, or over a blurred copy of itself).
//!    During a transition both segments are drawn into the transition's own textures and the
//!    transition shader mixes them.
//! 2. **Canvas:** the video, the overlay, then the titles on top, with the end fade applied.
//! 3. **Output:** the canvas converted for the preview (sRGB) or for the encoder (NV12).

use crate::model::{
    Anchor, Fitted, FrameAt, Framing, Montage, Place, Segment, Title, TitleStyle, Transition,
};
use crate::overlay::LayerSource;
use estream_capture::media::text::{self, TextSettings};
use estream_core::{BlendMode, Rgba8};
use estream_gpu::glam::{Affine2, Vec2};
use estream_gpu::{
    BuiltinKind, CANVAS_FORMAT, CanvasRenderer, Compositor, ConvertInput, DrawItem, FilterChain,
    FilterOp, FilterOutput, FilterRenderer, GpuContext, Nv12Frame, Nv12Target, OutputConverter,
    TransitionParams, TransitionRenderer, TransitionShader, TransitionTargets, YuvConverter,
    YuvMatrix, wgpu,
};

/// The frosted background is drawn at this fraction of the output size, then blurred.
const BACKDROP_DIVISOR: u32 = 4;
/// Blur radius in backdrop pixels.
const BACKDROP_BLUR: f32 = 16.0;
/// How much of the blurred copy shows over black (darkens it so the picture stands out).
const BACKDROP_OPACITY: f32 = 0.55;

/// The frosted background of one picture: a small cover-cropped copy and its blur.
struct Backdrop {
    size: (u32, u32),
    _texture: wgpu::Texture,
    view: wgpu::TextureView,
    binding: wgpu::BindGroup,
    pass: CanvasRenderer,
    blur: FilterChain,
}

impl Backdrop {
    fn new(
        gpu: &GpuContext,
        compositor: &Arc<Compositor>,
        filters: &mut FilterRenderer,
        frame: (u32, u32),
    ) -> Self {
        let size = (
            (frame.0 / BACKDROP_DIVISOR).max(16),
            (frame.1 / BACKDROP_DIVISOR).max(16),
        );
        let texture = gpu.create_render_texture("montage backdrop", size.0, size.1, CANVAS_FORMAT);
        let view = texture.create_view(&Default::default());
        let binding = compositor.create_source_binding(gpu, &view);
        let mut blur = FilterChain::new();
        blur.set_ops(filters, gpu, vec![FilterOp::Blur(BACKDROP_BLUR)]);
        Self {
            size,
            _texture: texture,
            view,
            binding,
            pass: CanvasRenderer::new(gpu, compositor.clone()),
            blur,
        }
    }
}

fn picture_item<'a>(binding: &'a wgpu::BindGroup, fitted: &Fitted, opacity: f32) -> DrawItem<'a> {
    let uv_min = Vec2::new(fitted.uv.x, fitted.uv.y);
    DrawItem {
        binding,
        matrix: Affine2::from_scale_angle_translation(
            Vec2::new(fitted.w, fitted.h),
            0.0,
            Vec2::new(fitted.x, fitted.y),
        ),
        uv_min,
        uv_max: uv_min + Vec2::new(fitted.uv.w, fitted.uv.h),
        opacity,
        blend: BlendMode::Normal,
        mask: None,
        clip: estream_gpu::DrawItem::FULL,
        morph: None,
        border: None,
    }
}

/// How a segment is framed.
#[derive(Clone, Copy)]
struct Look {
    framing: Framing,
    pan: f32,
    place: Place,
}

impl Look {
    fn of(montage: &Montage, i: usize, seg: &Segment) -> Self {
        Self {
            framing: montage.framing_of(i),
            pan: seg.pan,
            place: seg.place,
        }
    }
}

/// Draws one source picture framed into `target` (`frame` pixels): the frosted copy behind it
/// when its framing has one and the picture doesn't cover the frame.
#[allow(clippy::too_many_arguments)]
fn draw_picture(
    gpu: &GpuContext,
    encoder: &mut wgpu::CommandEncoder,
    filters: &FilterRenderer,
    backdrop: &mut Backdrop,
    pass: &mut CanvasRenderer,
    target: &wgpu::TextureView,
    frame: (u32, u32),
    source: &Source,
    look: Look,
) {
    let fitted = Fitted::new(source.size, frame, look.framing, look.pan, look.place);
    let frame_px = Vec2::new(frame.0 as f32, frame.1 as f32);
    let black = wgpu::Color::BLACK;
    let mut items = Vec::with_capacity(2);
    if look.framing.frosted() && !fitted.covers(frame) {
        let small = backdrop.size;
        let cover = Fitted::new(source.size, small, Framing::Fill, 0.0, Place::CENTER);
        backdrop.pass.render(
            gpu,
            encoder,
            &backdrop.view,
            Vec2::new(small.0 as f32, small.1 as f32),
            black,
            &[picture_item(&source.binding, &cover, 1.0)],
        );
        let blurred = backdrop.blur.run(
            filters,
            gpu,
            encoder,
            FilterOutput {
                binding: &backdrop.binding,
                width: small.0,
                height: small.1,
                texture: None,
            },
            0.0,
        );
        let binding = blurred.map_or(&backdrop.binding, |o| o.binding);
        let whole = Fitted {
            uv: crate::model::Crop::FULL,
            x: 0.0,
            y: 0.0,
            w: frame_px.x,
            h: frame_px.y,
        };
        items.push(picture_item(binding, &whole, BACKDROP_OPACITY));
    }
    items.push(picture_item(&source.binding, &fitted, 1.0));
    pass.render(gpu, encoder, target, frame_px, black, &items);
}
use estream_media::frames::FrameReader;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;

/// A push to the next segment with motion blur along the way.
pub const WHIP_SHADER: &str = "\
fn transition(uv: vec2<f32>, progress: f32) -> vec4<f32> {
    let shift = ease(progress);
    let blur = sin(progress * 3.14159265) * 0.08;
    var acc = vec4<f32>(0.0);
    for (var i = 0; i < 9; i = i + 1) {
        let u = uv.x + shift + (f32(i) / 8.0 - 0.5) * blur;
        if (u < 1.0) {
            acc = acc + from_color(vec2<f32>(u, uv.y));
        } else {
            acc = acc + to_color(vec2<f32>(u - 1.0, uv.y));
        }
    }
    return acc / 9.0;
}
";

#[derive(Debug, thiserror::Error)]
pub enum RenderError {
    #[error("{0}")]
    Media(#[from] estream_media::MediaError),
    #[error("{0}")]
    Gpu(#[from] estream_gpu::GpuError),
    #[error("{0} is missing")]
    Missing(String),
    /// The overlay page couldn't be drawn.
    #[error("{0}")]
    Overlay(String),
}

/// One source file in use: its reader and its frame on the GPU.
struct Source {
    reader: FrameReader,
    frame: Nv12Frame,
    binding: wgpu::BindGroup,
    /// The source time of the frame on the GPU (avoids re-uploading the same frame).
    shown: Option<f64>,
    /// Size of the decoded picture.
    size: (u32, u32),
}

/// The overlay's newest picture.
struct LayerTexture {
    texture: wgpu::Texture,
    binding: wgpu::BindGroup,
}

/// A title's text rendered to a texture.
struct TitleTexture {
    key: (String, TitleStyle, u32),
    _texture: wgpu::Texture,
    binding: wgpu::BindGroup,
    size: (u32, u32),
}

pub struct Renderer {
    gpu: GpuContext,
    width: u32,
    height: u32,
    compositor: Arc<Compositor>,
    yuv: Arc<YuvConverter>,
    transitions: TransitionRenderer,
    targets: TransitionTargets,
    /// Pass renderers (each owns its uniforms, so passes can share one submission).
    from_pass: CanvasRenderer,
    to_pass: CanvasRenderer,
    video_pass: CanvasRenderer,
    canvas_pass: CanvasRenderer,
    /// Kept alive for its view and binding.
    _video: wgpu::Texture,
    video_view: wgpu::TextureView,
    video_binding: wgpu::BindGroup,
    canvas: wgpu::Texture,
    canvas_view: wgpu::TextureView,
    converter: Arc<OutputConverter>,
    convert_input: ConvertInput,
    nv12: Nv12Target,
    sources: HashMap<PathBuf, Source>,
    titles: HashMap<u64, TitleTexture>,
    layers: Option<Box<dyn LayerSource>>,
    layer: Option<LayerTexture>,
    /// Wait for the overlay's exact picture (exports) or take the newest (previews).
    exact: bool,
    /// The last frame shows an earlier overlay picture: draw it again soon.
    layer_late: bool,
    layer_error: Option<String>,
    filters: FilterRenderer,
    /// Frosted backgrounds: the shown segment (or the one a transition leaves), and the one
    /// a transition enters.
    backdrops: [Backdrop; 2],
}

impl Renderer {
    pub fn new(gpu: &GpuContext, width: u32, height: u32) -> Self {
        let (width, height) = (width.max(2) & !1, height.max(2) & !1);
        let compositor = Compositor::new(gpu);
        let mut transitions = TransitionRenderer::new(gpu);
        if !transitions.prepare_custom(gpu, WHIP_SHADER) {
            tracing::error!("the whip transition shader didn't compile; whips will fade");
        }
        let targets = transitions.create_targets(gpu, width, height);
        let video = gpu.create_render_texture("montage video", width, height, CANVAS_FORMAT);
        let video_view = video.create_view(&Default::default());
        let video_binding = compositor.create_source_binding(gpu, &video_view);
        let canvas = gpu.create_render_texture("montage canvas", width, height, CANVAS_FORMAT);
        let canvas_view = canvas.create_view(&Default::default());
        let converter = OutputConverter::new(gpu);
        let convert_input = converter.create_input(gpu, &canvas_view);
        let mut filters = FilterRenderer::new(gpu, compositor.clone());
        let backdrops = [
            Backdrop::new(gpu, &compositor, &mut filters, (width, height)),
            Backdrop::new(gpu, &compositor, &mut filters, (width, height)),
        ];
        Self {
            filters,
            backdrops,
            gpu: gpu.clone(),
            width,
            height,
            yuv: YuvConverter::new(gpu),
            transitions,
            targets,
            from_pass: CanvasRenderer::new(gpu, compositor.clone()),
            to_pass: CanvasRenderer::new(gpu, compositor.clone()),
            video_pass: CanvasRenderer::new(gpu, compositor.clone()),
            canvas_pass: CanvasRenderer::new(gpu, compositor.clone()),
            compositor,
            _video: video,
            video_view,
            video_binding,
            canvas,
            canvas_view,
            converter,
            convert_input,
            nv12: Nv12Target::new(gpu, width, height),
            sources: HashMap::new(),
            titles: HashMap::new(),
            layers: None,
            layer: None,
            exact: false,
            layer_late: false,
            layer_error: None,
        }
    }

    pub fn size(&self) -> (u32, u32) {
        (self.width, self.height)
    }

    /// Draws overlays with `layers`. With `exact`, every frame waits for its own overlay
    /// picture and fails without it; otherwise the newest one is used.
    pub fn set_layers(&mut self, layers: Box<dyn LayerSource>, exact: bool) {
        self.layers = Some(layers);
        self.exact = exact;
    }

    /// Takes the overlay drawing back (for a renderer of another size).
    pub fn take_layers(&mut self) -> Option<Box<dyn LayerSource>> {
        self.layers.take()
    }

    /// Whether the last frame is still waiting for its overlay picture (never when exact).
    pub fn layer_late(&self) -> bool {
        self.layer_late
    }

    /// Why the last frame has no overlay, when it should have one.
    pub fn layer_error(&self) -> Option<&str> {
        self.layer_error.as_deref()
    }

    /// The canvas (linear `Rgba16Float`) after [`Renderer::render`].
    pub fn canvas(&self) -> &wgpu::Texture {
        &self.canvas
    }

    /// Closes readers of sources the montage no longer uses.
    pub fn forget_unused(&mut self, montage: &Montage) {
        self.sources
            .retain(|path, _| montage.segments.iter().any(|s| &s.source == path));
        self.titles
            .retain(|id, _| montage.titles.iter().any(|t| t.id == *id));
    }

    /// Uploads the frame of `path` showing at `time` (if it isn't the one already uploaded).
    fn prepare_source(
        &mut self,
        encoder: &mut wgpu::CommandEncoder,
        path: &Path,
        time: f64,
    ) -> Result<(), RenderError> {
        if !self.sources.contains_key(path) {
            if !path.is_file() {
                return Err(RenderError::Missing(path.display().to_string()));
            }
            let reader = FrameReader::open(path)?;
            let frame = self
                .yuv
                .create_frame(&self.gpu, reader.width, reader.height);
            let view = frame.output.create_view(&Default::default());
            let binding = self.compositor.create_source_binding(&self.gpu, &view);
            let size = (reader.width, reader.height);
            self.sources.insert(
                path.to_path_buf(),
                Source {
                    reader,
                    frame,
                    binding,
                    shown: None,
                    size,
                },
            );
        }
        let Some(source) = self.sources.get_mut(path) else {
            return Ok(());
        };
        let Some(picture) = source.reader.frame_at(time)? else {
            return Ok(());
        };
        if source.shown == Some(picture.time) {
            return Ok(());
        }
        if (picture.width, picture.height) != source.size {
            source.size = (picture.width, picture.height);
            source.frame = self
                .yuv
                .create_frame(&self.gpu, picture.width, picture.height);
            let view = source.frame.output.create_view(&Default::default());
            source.binding = self.compositor.create_source_binding(&self.gpu, &view);
        }
        source.frame.upload(
            &self.gpu,
            &picture.data,
            picture.width,
            YuvMatrix::for_height(picture.height),
            picture.full_range,
        );
        source.frame.convert(&self.yuv, encoder);
        source.shown = Some(picture.time);
        Ok(())
    }

    fn title_texture(&mut self, title: &Title) -> Option<&TitleTexture> {
        let key = (title.text.clone(), title.style, self.height);
        if self.titles.get(&title.id).is_none_or(|t| t.key != key) {
            let h = self.height as f64;
            let settings = match title.style {
                TitleStyle::Bold => TextSettings {
                    size: (h * 0.075).max(16.0),
                    color: Rgba8::WHITE,
                    outline: true,
                    outline_color: Rgba8::BLACK,
                    outline_width: (h * 0.005).max(2.0),
                    shadow: true,
                    shadow_offset: (h * 0.004).max(2.0),
                    align: "center".into(),
                    wrap_width: (self.width as f64 * 0.9) as i64,
                    ..TextSettings::default()
                },
                TitleStyle::Clean => TextSettings {
                    size: (h * 0.045).max(12.0),
                    color: Rgba8::WHITE,
                    shadow: true,
                    shadow_offset: (h * 0.003).max(1.5),
                    align: "center".into(),
                    wrap_width: (self.width as f64 * 0.9) as i64,
                    ..TextSettings::default()
                },
            };
            let pixels = text::render(&settings, &title.text);
            if pixels.width == 0 || pixels.height == 0 {
                self.titles.remove(&title.id);
                return None;
            }
            let texture = self.gpu.device.create_texture(&wgpu::TextureDescriptor {
                label: Some("montage title"),
                size: wgpu::Extent3d {
                    width: pixels.width,
                    height: pixels.height,
                    depth_or_array_layers: 1,
                },
                mip_level_count: 1,
                sample_count: 1,
                dimension: wgpu::TextureDimension::D2,
                format: wgpu::TextureFormat::Rgba8UnormSrgb,
                usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
                view_formats: &[],
            });
            self.gpu.queue.write_texture(
                texture.as_image_copy(),
                &pixels.rgba,
                wgpu::TexelCopyBufferLayout {
                    offset: 0,
                    bytes_per_row: Some(pixels.width * 4),
                    rows_per_image: Some(pixels.height),
                },
                texture.size(),
            );
            let binding = self
                .compositor
                .create_source_binding(&self.gpu, &texture.create_view(&Default::default()));
            self.titles.insert(
                title.id,
                TitleTexture {
                    key,
                    _texture: texture,
                    binding,
                    size: (pixels.width, pixels.height),
                },
            );
        }
        self.titles.get(&title.id)
    }

    /// Gets the overlay picture for timeline time `t` ready; its opacity when there is one.
    fn prepare_layer(&mut self, montage: &Montage, t: f64) -> Result<Option<f32>, RenderError> {
        self.layer_late = false;
        self.layer_error = None;
        let (Some(overlay), Some((at, opacity))) = (&montage.overlay, montage.overlay_at(t)) else {
            return Ok(None);
        };
        let result = match &mut self.layers {
            Some(layers) => layers.picture(overlay, (self.width, self.height), at, self.exact),
            None => Err("overlays can't be drawn here".to_owned()),
        };
        let picture = match result {
            Ok(Some(p)) => p,
            Ok(None) => {
                self.layer_late = true;
                return Ok(None);
            }
            Err(e) if self.exact => return Err(RenderError::Overlay(e)),
            Err(e) => {
                self.layer_error = Some(e);
                return Ok(None);
            }
        };
        self.layer_late = !picture.current;
        let size = wgpu::Extent3d {
            width: picture.width,
            height: picture.height,
            depth_or_array_layers: 1,
        };
        let fits = self
            .layer
            .as_ref()
            .is_some_and(|l| l.texture.size() == size);
        if !fits {
            let texture = self.gpu.device.create_texture(&wgpu::TextureDescriptor {
                label: Some("montage overlay"),
                size,
                mip_level_count: 1,
                sample_count: 1,
                dimension: wgpu::TextureDimension::D2,
                format: wgpu::TextureFormat::Rgba8UnormSrgb,
                usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
                view_formats: &[],
            });
            let binding = self
                .compositor
                .create_source_binding(&self.gpu, &texture.create_view(&Default::default()));
            self.layer = Some(LayerTexture { texture, binding });
        }
        if (picture.changed || !fits)
            && let Some(layer) = &self.layer
        {
            self.gpu.queue.write_texture(
                layer.texture.as_image_copy(),
                picture.rgba,
                wgpu::TexelCopyBufferLayout {
                    offset: 0,
                    bytes_per_row: Some(picture.width * 4),
                    rows_per_image: Some(picture.height),
                },
                size,
            );
        }
        Ok(Some(opacity))
    }

    /// Draws timeline time `t` of `montage` into the canvas.
    pub fn render(&mut self, montage: &Montage, t: f64) -> Result<(), RenderError> {
        let mut encoder = self.gpu.device.create_command_encoder(&Default::default());
        let canvas_size = Vec2::new(self.width as f32, self.height as f32);
        let black = wgpu::Color::BLACK;
        let duration = montage.duration();
        let fade = if montage.fade_out > 0.0 {
            ((duration - t) / montage.fade_out as f64).clamp(0.0, 1.0) as f32
        } else {
            1.0
        };

        // 1. Video.
        let frame = montage.frame_at(t);
        let has_video = !matches!(frame, FrameAt::Black);
        match frame {
            FrameAt::Black => {}
            FrameAt::Segment(i, st) => {
                let seg = &montage.segments[i];
                self.prepare_source(&mut encoder, &seg.source, st)?;
                let frame = (self.width, self.height);
                let look = Look::of(montage, i, seg);
                let [backdrop, _] = &mut self.backdrops;
                if let Some(src) = self.sources.get(&seg.source) {
                    draw_picture(
                        &self.gpu,
                        &mut encoder,
                        &self.filters,
                        backdrop,
                        &mut self.video_pass,
                        &self.video_view,
                        frame,
                        src,
                        look,
                    );
                }
            }
            FrameAt::Transition {
                from,
                to,
                transition,
                progress,
            } => {
                let (a, b) = (&montage.segments[from.0], &montage.segments[to.0]);
                self.prepare_source(&mut encoder, &a.source, from.1)?;
                self.prepare_source(&mut encoder, &b.source, to.1)?;
                let frame = (self.width, self.height);
                let (look_a, look_b) = (Look::of(montage, from.0, a), Look::of(montage, to.0, b));
                if let (Some(sa), Some(sb)) =
                    (self.sources.get(&a.source), self.sources.get(&b.source))
                {
                    let [backdrop_a, backdrop_b] = &mut self.backdrops;
                    draw_picture(
                        &self.gpu,
                        &mut encoder,
                        &self.filters,
                        backdrop_a,
                        &mut self.from_pass,
                        &self.targets.from_view,
                        frame,
                        sa,
                        look_a,
                    );
                    draw_picture(
                        &self.gpu,
                        &mut encoder,
                        &self.filters,
                        backdrop_b,
                        &mut self.to_pass,
                        &self.targets.to_view,
                        frame,
                        sb,
                        look_b,
                    );
                    let (shader, params) = match transition {
                        Transition::Whip { .. } => (
                            TransitionShader::Custom(WHIP_SHADER),
                            TransitionParams::default(),
                        ),
                        Transition::DipToBlack { .. } => (
                            TransitionShader::Builtin(BuiltinKind::FadeToColor),
                            TransitionParams {
                                color: [0.0, 0.0, 0.0, 1.0],
                                ..TransitionParams::default()
                            },
                        ),
                        Transition::Crossfade { .. } | Transition::Cut => (
                            TransitionShader::Builtin(BuiltinKind::Fade),
                            TransitionParams::default(),
                        ),
                    };
                    self.transitions.render(
                        &self.gpu,
                        &mut encoder,
                        &self.targets,
                        &self.video_view,
                        &shader,
                        &TransitionParams { progress, ..params },
                    );
                }
            }
        }

        let layer_opacity = self.prepare_layer(montage, t)?;

        // 2. Canvas: the video, then the overlay, then the titles.
        let mut title_items: Vec<(u64, Affine2, f32)> = Vec::new();
        let showing: Vec<Title> = montage.titles_at(t).cloned().collect();
        for title in &showing {
            let (w, h) = (self.width as f32, self.height as f32);
            let Some(tex) = self.title_texture(title) else {
                continue;
            };
            let size = Vec2::new(tex.size.0 as f32, tex.size.1 as f32);
            let x = (w - size.x) / 2.0;
            let y = match title.anchor {
                Anchor::Top => h * 0.08,
                Anchor::Center => (h - size.y) / 2.0,
                Anchor::Bottom => h * 0.88 - size.y,
            };
            // Quick fades in and out.
            let edge = 0.25;
            let into = (t - title.start) / edge;
            let out = (title.start + title.dur - t) / edge;
            let opacity = into.min(out).clamp(0.0, 1.0) as f32 * fade;
            title_items.push((
                title.id,
                Affine2::from_scale_angle_translation(size, 0.0, Vec2::new(x, y)),
                opacity,
            ));
        }
        let mut items = Vec::with_capacity(2 + title_items.len());
        if has_video {
            items.push(DrawItem {
                binding: &self.video_binding,
                matrix: Affine2::from_scale(canvas_size),
                uv_min: Vec2::ZERO,
                uv_max: Vec2::ONE,
                opacity: fade,
                blend: BlendMode::Normal,
                mask: None,
                clip: estream_gpu::DrawItem::FULL,
                morph: None,
                border: None,
            });
        }
        if let (Some(opacity), Some(layer)) = (layer_opacity, &self.layer) {
            items.push(DrawItem {
                binding: &layer.binding,
                matrix: Affine2::from_scale(canvas_size),
                uv_min: Vec2::ZERO,
                uv_max: Vec2::ONE,
                opacity: opacity * fade,
                blend: BlendMode::Normal,
                mask: None,
                clip: estream_gpu::DrawItem::FULL,
                morph: None,
                border: None,
            });
        }
        for (id, matrix, opacity) in &title_items {
            if let Some(tex) = self.titles.get(id) {
                items.push(DrawItem {
                    binding: &tex.binding,
                    matrix: *matrix,
                    uv_min: Vec2::ZERO,
                    uv_max: Vec2::ONE,
                    opacity: *opacity,
                    blend: BlendMode::Normal,
                    mask: None,
                    clip: estream_gpu::DrawItem::FULL,
                    morph: None,
                    border: None,
                });
            }
        }
        self.canvas_pass.render(
            &self.gpu,
            &mut encoder,
            &self.canvas_view,
            canvas_size,
            black,
            &items,
        );
        self.gpu.queue.submit([encoder.finish()]);
        Ok(())
    }

    /// Writes the canvas into `target` (from [`estream_gpu::preview_target_view`]) for display.
    pub fn to_preview(&self, target: &wgpu::TextureView) {
        let mut encoder = self.gpu.device.create_command_encoder(&Default::default());
        self.converter
            .to_srgb(&mut encoder, &self.convert_input, target);
        self.gpu.queue.submit([encoder.finish()]);
    }

    /// The canvas as tightly packed NV12 (for the encoder). Waits for the GPU.
    pub fn read_nv12(&self) -> Result<Vec<u8>, RenderError> {
        let mut encoder = self.gpu.device.create_command_encoder(&Default::default());
        self.converter
            .to_nv12(&mut encoder, &self.convert_input, &self.nv12);
        self.gpu.queue.submit([encoder.finish()]);
        let mut data = estream_gpu::readback::read_texture(&self.gpu, &self.nv12.y)?;
        data.extend(estream_gpu::readback::read_texture(
            &self.gpu,
            &self.nv12.uv,
        )?);
        Ok(data)
    }

    /// The canvas as sRGB RGBA8 pixels (tests, thumbnails). Waits for the GPU.
    pub fn read_rgba(&self) -> Result<Vec<u8>, RenderError> {
        let texture = estream_gpu::create_preview_texture(&self.gpu, self.width, self.height);
        self.to_preview(&estream_gpu::preview_target_view(&texture));
        Ok(estream_gpu::readback::read_texture(&self.gpu, &texture)?)
    }
}
