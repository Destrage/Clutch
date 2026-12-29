//! The video pipeline: keeps runtime sources in sync with the render graph,
//! renders each canvas on its own frame clock, and publishes the results.

use crate::feed::{ConvertFrom, GpuRing, ReadbackRing, VideoConsumer};
use crate::filters::Filters;
use crate::frame_clock::{FrameClock, FrameTick, wait_until};
use crate::gpu_export::GpuExport;
use crate::graph::{CanvasGraph, FlatItem, ItemAnimationRun, RenderGraph, TransitionGraph};
use crate::source::{SourceContext, SourceRegistry, SourceStatus, VideoSource};
use crate::watchdog::{FinishGuard, Stage, VideoProgress};
use estream_core::color::srgb_to_linear;
use estream_core::{CanvasId, EngineClock, Rgba8, SourceId, Timestamp};
use estream_gpu::{
    BuiltinKind, CANVAS_FORMAT, CanvasRenderer, Compositor, ConvertInput, DrawItem, FilterOutput,
    GpuContext, Morph, MorphEnd, OutputConverter, PreviewBridge, TransitionParams,
    TransitionRenderer, TransitionShader, TransitionTargets, wgpu,
};
use estream_project::TransitionKind;
use glam::Vec2;
use serde_json::Value;
use std::collections::HashMap;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::time::{Duration, Instant};

/// Frames kept per canvas so readers can use one while the next is rendered.
pub const OUTPUT_RING: usize = 3;
const NO_FRAME: u64 = u64::MAX;

#[derive(Debug)]
struct OutputSlot {
    preview: wgpu::Texture,
    /// The preview as the UI's device sees it, when the UI has its own device.
    ui_preview: Option<wgpu::Texture>,
    /// The bridge's frame value that drew this slot's preview; 0 when it was left alone.
    ready: AtomicU64,
    /// The UI's last copy from this slot; it is redrawn only once that copy has finished.
    released: AtomicU64,
}

/// Performance counters for a canvas.
#[derive(Debug, Default)]
pub struct CanvasStats {
    pub rendered: AtomicU64,
    pub lagged: AtomicU64,
    /// CPU time spent recording the last frame, in nanoseconds.
    pub last_render_ns: AtomicU64,
    /// Frames not delivered to an encoder (readback or encoder queue busy).
    pub encoder_dropped: AtomicU64,
}

/// The published output of one canvas. Shared with the UI and outputs.
#[derive(Debug)]
pub struct CanvasOutput {
    pub id: CanvasId,
    pub width: u32,
    pub height: u32,
    slots: [OutputSlot; OUTPUT_RING],
    /// `(sequence << 8) | slot` of the most recent finished frame.
    latest: AtomicU64,
    timestamp: AtomicU64,
    pub stats: CanvasStats,
    /// Shares the previews with a UI on its own device.
    bridge: Option<Arc<PreviewBridge>>,
}

/// A finished canvas frame.
#[derive(Clone, Copy, Debug)]
pub struct CanvasFrame<'a> {
    /// The frame as an sRGB 8-bit picture.
    pub preview: &'a wgpu::Texture,
    pub sequence: u64,
    pub timestamp: Timestamp,
    slot: usize,
}

impl CanvasOutput {
    /// `hidden`: nothing shows it, so its previews are only a pixel.
    fn new(gpu: &GpuContext, id: CanvasId, width: u32, height: u32, hidden: bool) -> Self {
        let slots = std::array::from_fn(|_| {
            let shared = gpu
                .bridge
                .as_ref()
                .filter(|_| !hidden)
                .and_then(|b| b.create_preview(width, height));
            let (w, h) = if hidden { (1, 1) } else { (width, height) };
            let (preview, ui_preview) = match shared {
                Some((preview, ui)) => (preview, Some(ui)),
                None => (estream_gpu::create_preview_texture(gpu, w, h), None),
            };
            OutputSlot {
                preview,
                ui_preview,
                ready: AtomicU64::new(0),
                released: AtomicU64::new(0),
            }
        });
        Self {
            id,
            width,
            height,
            slots,
            latest: AtomicU64::new(NO_FRAME),
            timestamp: AtomicU64::new(0),
            stats: CanvasStats::default(),
            bridge: gpu.bridge.clone(),
        }
    }

    /// Whether `slot`'s preview can be redrawn: the UI has finished copying it (always, when
    /// the UI shares the engine's device).
    fn preview_free(&self, slot: usize) -> bool {
        match (&self.bridge, &self.slots[slot].ui_preview) {
            (Some(bridge), Some(_)) => {
                bridge.copied(self.slots[slot].released.load(Ordering::Acquire))
            }
            _ => true,
        }
    }

    /// The latest completed frame, if any has been rendered yet.
    pub fn latest(&self) -> Option<CanvasFrame<'_>> {
        let packed = self.latest.load(Ordering::Acquire);
        if packed == NO_FRAME {
            return None;
        }
        let index = (packed & 0xff) as usize;
        let slot = &self.slots[index];
        Some(CanvasFrame {
            preview: &slot.preview,
            sequence: packed >> 8,
            timestamp: Timestamp(self.timestamp.load(Ordering::Acquire)),
            slot: index,
        })
    }

    /// Copies `frame`'s preview into `target`, a texture on `ui`'s device of the same size,
    /// ordered after the engine's work on the GPU. `false` (nothing copied) when the engine left
    /// this frame's preview alone; keep the last picture.
    pub fn copy_preview(
        &self,
        ui: &GpuContext,
        frame: &CanvasFrame<'_>,
        target: &wgpu::Texture,
    ) -> bool {
        let slot = &self.slots[frame.slot];
        let ready = slot.ready.load(Ordering::Acquire);
        if ready == 0 {
            return false;
        }
        match (&self.bridge, &slot.ui_preview) {
            (Some(bridge), Some(shared)) => {
                let copy = bridge.copy_to_ui(ui, shared, target, ready);
                slot.released.store(copy, Ordering::Release);
            }
            _ => {
                let mut encoder = ui.device.create_command_encoder(&Default::default());
                encoder.copy_texture_to_texture(
                    frame.preview.as_image_copy(),
                    target.as_image_copy(),
                    frame.preview.size(),
                );
                ui.queue.submit([encoder.finish()]);
            }
        }
        true
    }

    /// `ready`: the bridge's frame value when the slot's preview was drawn, 0 when not.
    fn publish(&self, sequence: u64, slot: usize, timestamp: Timestamp, ready: u64) {
        self.slots[slot].ready.store(ready, Ordering::Release);
        self.timestamp.store(timestamp.0, Ordering::Release);
        self.latest
            .store((sequence << 8) | slot as u64, Ordering::Release);
    }
}

/// A canvas output's preview as the UI shows it. When the UI has its own GPU device, each new
/// frame's preview is copied into one of two textures on the UI's device (alternating, so the
/// picture handed to the UI changes); otherwise the engine's preview is shown as it is.
#[derive(Debug, Default)]
pub struct UiPreview {
    textures: [Option<wgpu::Texture>; 2],
    next: usize,
}

impl UiPreview {
    /// The picture to show for `frame` of `output`, on `ui`'s device. `None` when the engine
    /// left this frame's preview alone (the UI was still copying it); keep the last one.
    pub fn show(
        &mut self,
        ui: &GpuContext,
        output: &CanvasOutput,
        frame: &CanvasFrame<'_>,
    ) -> Option<wgpu::Texture> {
        let slot = &output.slots[frame.slot];
        let (Some(bridge), Some(shared)) = (&output.bridge, &slot.ui_preview) else {
            return Some(frame.preview.clone());
        };
        let ready = slot.ready.load(Ordering::Acquire);
        if ready == 0 {
            return None;
        }
        let size = shared.size();
        let i = self.next;
        self.next ^= 1;
        let target = match &self.textures[i] {
            Some(t) if t.size() == size => t.clone(),
            _ => {
                let t = estream_gpu::create_preview_texture(ui, size.width, size.height);
                self.textures[i] = Some(t.clone());
                t
            }
        };
        let copy = bridge.copy_to_ui(ui, shared, &target, ready);
        slot.released.store(copy, Ordering::Release);
        Some(target)
    }
}

/// Runtime information about a source, published to consumers.
#[derive(Clone, Debug, PartialEq)]
pub struct SourceInfo {
    pub status: SourceStatus,
    /// Size of the latest frame, if one exists.
    pub size: Option<estream_core::Size>,
    /// Frames a second the source delivers, if it knows.
    pub frame_rate: Option<f64>,
    /// Size of the picture as scenes show it, after the source's filters.
    pub drawn: Option<estream_core::Size>,
}

struct SourceSlot {
    kind: String,
    settings: Value,
    instance: Option<Box<dyn VideoSource>>,
    status: SourceStatus,
}

struct CanvasSlot {
    output: Arc<CanvasOutput>,
    renderer: CanvasRenderer,
    clock: FrameClock,
    /// The 16-bit canvases, made on the first frame that is composited: a canvas that only
    /// ever passes one source through never needs them.
    composite: Option<Composite>,
    preview_views: [wgpu::TextureView; OUTPUT_RING],
    sequence: u64,
    background: wgpu::Color,
    /// The gradient background, drawn under every item (`None` when solid).
    paint: Option<CanvasPaint>,
    /// NV12 readback for CPU encoders, one ring per frame size encoders ask for (only
    /// while one is attached).
    readbacks: Vec<ReadbackRing>,
    /// NV12 planes kept on the GPU for hardware encoders, one ring per frame size.
    gpu_rings: Vec<GpuRing>,
    /// Renders the outgoing scene during transitions (separate uniform buffer).
    from_renderer: Option<CanvasRenderer>,
    /// Draws moving and animated items over a running transition (own uniform buffer).
    over_renderer: Option<CanvasRenderer>,
    /// Outgoing / incoming scratch canvases, allocated on the first transition.
    transition_targets: Option<TransitionTargets>,
    /// Studio-mode Preview render (only while studio mode is on).
    preview: Option<StudioPreview>,
    /// Whether this frame drew the preview (it is left alone while the UI copies it).
    drawn: bool,
    /// The preview is still to be drawn this frame: a full-size encoder conversion draws it in
    /// the same pass, otherwise [`VideoCore::finish_preview`] does.
    preview_due: bool,
    /// Single-source pass-through: conversion inputs that read a source's frames directly,
    /// one per texture (cleared while the canvas is composited).
    direct_inputs: Vec<(wgpu::TextureView, ConvertInput)>,
    /// This frame was not composited: conversions read `direct_inputs[i]`.
    direct: Option<usize>,
}

/// Conversion inputs kept per canvas for pass-through (a capture ring has four textures).
const DIRECT_INPUTS: usize = 4;

/// One linear-light `Rgba16Float` canvas per output slot, with the conversion inputs that
/// read them.
struct Composite {
    views: [wgpu::TextureView; OUTPUT_RING],
    inputs: [ConvertInput; OUTPUT_RING],
}

impl Composite {
    fn new(gpu: &GpuContext, converter: &OutputConverter, width: u32, height: u32) -> Self {
        let views: [wgpu::TextureView; OUTPUT_RING] = std::array::from_fn(|_| {
            gpu.create_render_texture("canvas", width, height, CANVAS_FORMAT)
                .create_view(&Default::default())
        });
        let inputs = std::array::from_fn(|i| converter.create_input(gpu, &views[i]));
        Self { views, inputs }
    }
}

/// What a canvas frame's conversions read: the source frame in pass-through, else the canvas.
/// `None` only if neither exists, which a rendered frame rules out.
fn convert_input<'a>(
    direct: Option<usize>,
    direct_inputs: &'a [(wgpu::TextureView, ConvertInput)],
    composite: Option<&'a Composite>,
    slot: usize,
) -> Option<&'a ConvertInput> {
    match direct.and_then(|i| direct_inputs.get(i)) {
        Some((_, input)) => Some(input),
        None => composite.map(|c| &c.inputs[slot]),
    }
}

/// Whether `item` draws its whole source over the whole canvas at 1:1, as it is: then the
/// canvas is exactly that source over the background.
fn covers_canvas(item: &DrawItem<'_>, size: Vec2) -> bool {
    let m = item.matrix;
    let close = |a: Vec2, b: Vec2| (a - b).abs().max_element() < 1e-3;
    close(m.matrix2.x_axis, Vec2::new(size.x, 0.0))
        && close(m.matrix2.y_axis, Vec2::new(0.0, size.y))
        && close(m.translation, Vec2::ZERO)
        && item.uv_min == Vec2::ZERO
        && item.uv_max == Vec2::ONE
        && item.opacity >= 1.0
        && item.blend == estream_core::BlendMode::Normal
        && item.mask.is_none()
        && item.clip == estream_gpu::DrawItem::FULL
        && item.morph.is_none()
        && item.border.is_none()
}

/// A second render of the canvas showing the studio Preview scene. UI only; never encoded.
struct StudioPreview {
    output: Arc<CanvasOutput>,
    renderer: CanvasRenderer,
    composite: Composite,
    preview_views: [wgpu::TextureView; OUTPUT_RING],
    sequence: u64,
    /// Slot rendered this frame, published with the program frame, and whether its preview
    /// was drawn.
    pending: Option<(usize, bool)>,
}

impl StudioPreview {
    /// `frame`: the bridge's frame value of the submit that drew it.
    fn publish(&mut self, timestamp: Timestamp, frame: u64) {
        if let Some((slot, drawn)) = self.pending.take() {
            self.sequence += 1;
            let ready = if drawn { frame } else { 0 };
            self.output.publish(self.sequence, slot, timestamp, ready);
            self.output.stats.rendered.fetch_add(1, Ordering::Relaxed);
        }
    }
}

/// What items are drawn from this frame.
#[derive(Clone, Copy)]
struct Ctx<'a> {
    sources: &'a HashMap<SourceId, SourceSlot>,
    filters: &'a Filters,
    fills: &'a crate::fill::Fills,
    masks: &'a crate::masks::Masks,
    /// Canvas size in pixels.
    canvas: Vec2,
    now: Timestamp,
}

/// An effect layer (covering the item grown by `pad` on each side) for an item at `matrix`.
fn effect_item<'a>(
    (tex, pad): &'a (crate::masks::Tex, Vec2),
    matrix: glam::Affine2,
    opacity: f32,
    clip: [f32; 4],
) -> DrawItem<'a> {
    DrawItem {
        binding: &tex.binding,
        matrix: matrix
            * glam::Affine2::from_translation(-*pad)
            * glam::Affine2::from_scale(Vec2::ONE + 2.0 * *pad),
        uv_min: Vec2::ZERO,
        uv_max: Vec2::ONE,
        opacity,
        blend: estream_core::BlendMode::Normal,
        mask: None,
        clip: crate::motion::padded_clip(clip, *pad),
        morph: None,
        border: None,
    }
}

/// Collects drawable items for `flats` into `out`, except those `skip` picks (by index).
/// Sources without a frame draw nothing.
fn push_items<'a>(
    ctx: Ctx<'a>,
    flats: &[FlatItem],
    skip: impl Fn(usize) -> bool,
    out: &mut Vec<DrawItem<'a>>,
) {
    for (i, flat) in flats.iter().enumerate() {
        if !skip(i) {
            push_item(ctx, flat, flat.run, out);
        }
    }
}

/// Draws one item (its fill, effects and itself), changed by a show or hide animation `run`.
fn push_item<'a>(
    ctx: Ctx<'a>,
    flat: &FlatItem,
    run: Option<ItemAnimationRun>,
    out: &mut Vec<DrawItem<'a>>,
) {
    let Some((binding, size)) = source_frame(ctx.sources, ctx.filters, flat.source) else {
        return;
    };
    let layout = flat.transform.layout(flat.crop, size);
    if layout.size.x <= 0.0 || layout.size.y <= 0.0 {
        return;
    }
    let drawn = match flat.mask {
        Some(_) => match ctx.masks.get(flat.item) {
            Some(drawn) => Some(drawn),
            None => return, // the first mask is still baking
        },
        None => None,
    };
    let matrix = flat.parent * layout.matrix;
    let look = match run {
        Some(r) => {
            let presence = r.presence(ctx.now);
            if presence <= 0.0 {
                return;
            }
            crate::motion::animate(r.animation.kind, r.showing, presence, matrix, ctx.canvas)
        }
        None => crate::motion::Look::NONE,
    };
    let opacity = flat.opacity * look.opacity;
    if let Some(mut fill) = ctx.fills.item(flat) {
        fill.matrix = look.delta * fill.matrix;
        fill.opacity *= look.opacity;
        fill.clip = look.clip;
        out.push(fill);
    }
    let matrix = look.delta * matrix;
    if let Some(under) = drawn.and_then(|d| d.under.as_ref()) {
        out.push(effect_item(under, matrix, opacity, look.clip));
    }
    out.push(DrawItem {
        binding,
        matrix,
        uv_min: layout.uv_min,
        uv_max: layout.uv_max,
        opacity,
        blend: flat.blend,
        mask: drawn.and_then(|d| d.mask.as_ref()).map(|m| &m.binding),
        clip: look.clip,
        morph: None,
        border: None,
    });
    if let Some(over) = drawn.and_then(|d| d.over.as_ref()) {
        out.push(effect_item(over, matrix, opacity, look.clip));
    }
}

/// Draws an item on its way from its place `a` in the old scene to `b` in the new one, at
/// eased progress `t`: placement, crop and opacity in between, its outline morphing between
/// the two masks, and fills and edge effects crossfading.
fn push_pair<'a>(
    ctx: Ctx<'a>,
    a: &FlatItem,
    b: &FlatItem,
    t: f32,
    curved: bool,
    out: &mut Vec<DrawItem<'a>>,
) {
    let Some((binding, size)) = source_frame(ctx.sources, ctx.filters, b.source) else {
        return;
    };
    let (la, lb) = (
        a.transform.layout(a.crop, size),
        b.transform.layout(b.crop, size),
    );
    if la.size.min_element() <= 0.0 || lb.size.min_element() <= 0.0 {
        push_item(ctx, b, None, out);
        return;
    }
    let (ma, mb) = (a.parent * la.matrix, b.parent * lb.matrix);
    let matrix = crate::motion::between(ma, mb, t, curved);
    let w = t.clamp(0.0, 1.0);
    let drawn = |f: &FlatItem| f.mask.as_ref().and_then(|_| ctx.masks.get(f.item));
    let (da, db) = (drawn(a), drawn(b));
    // Edge effects are baked for each end's outline. When the outline changes shape they fit
    // it only near their own end, so they hand over early and late instead of crossfading all
    // the way (a border would otherwise hang around the old shape).
    fn shape(f: &FlatItem) -> Option<(&[estream_project::MaskShape], bool)> {
        f.mask
            .as_ref()
            .filter(|m| m.cuts())
            .map(|m| (m.shapes.as_slice(), m.invert))
    }
    let (ea, eb) = if shape(a) != shape(b) {
        (
            1.0 - crate::motion::smoothstep(0.0, 0.3, w),
            crate::motion::smoothstep(0.7, 1.0, w),
        )
    } else {
        (1.0 - w, w)
    };
    let ends = [
        (a, crate::motion::delta(ma, matrix), 1.0 - w, ea, da),
        (b, crate::motion::delta(mb, matrix), w, eb, db),
    ];
    for (flat, delta, weight, _, _) in ends {
        if let Some(mut fill) = ctx.fills.item(flat) {
            fill.matrix = delta * fill.matrix;
            fill.opacity *= weight;
            out.push(fill);
        }
    }
    for (flat, _, _, weight, d) in ends {
        if let Some(under) = d.and_then(|d| d.under.as_ref()) {
            out.push(effect_item(
                under,
                matrix,
                flat.opacity * weight,
                DrawItem::FULL,
            ));
        }
    }
    let cuts = |f: &FlatItem| f.mask.as_ref().is_some_and(|m| m.cuts());
    let end = |f: &FlatItem, d: Option<&'a crate::masks::Drawn>| match d
        .and_then(|d| d.field.as_ref())
        .filter(|_| cuts(f))
    {
        Some(field) => MorphEnd::Field(&field.binding),
        None => MorphEnd::Rect,
    };
    let feather = |f: &FlatItem| {
        f.mask.as_ref().filter(|m| m.cuts()).map_or(0.0, |m| {
            m.shapes.iter().map(|s| s.feather).fold(0.0, f32::max)
        })
    };
    let opacity = a.opacity + (b.opacity - a.opacity) * w;
    let morph = (cuts(a) || cuts(b)).then(|| Morph {
        from: end(a, da),
        to: end(b, db),
        t: w,
        feather: feather(a) + (feather(b) - feather(a)) * w,
    });
    out.push(DrawItem {
        binding,
        matrix,
        uv_min: la.uv_min.lerp(lb.uv_min, w),
        uv_max: la.uv_max.lerp(lb.uv_max, w),
        opacity,
        blend: if w < 0.5 { a.blend } else { b.blend },
        mask: None,
        clip: DrawItem::FULL,
        morph,
        border: None,
    });
    // While the outline changes, a border is drawn along it every frame (in between the two
    // borders) instead of handing over baked ones. Not with an inner glow: it is baked into the
    // same layer as the border.
    let border = match morph {
        Some(_) if shape(a) != shape(b) && !inner_glow(a) && !inner_glow(b) => {
            morph_border(a, b, w, matrix)
        }
        _ => None,
    };
    match (border, morph) {
        (Some((border, quad)), Some(m)) => out.push(DrawItem {
            binding,
            matrix: quad,
            uv_min: Vec2::ZERO,
            uv_max: Vec2::ONE,
            opacity,
            blend: estream_core::BlendMode::Normal,
            mask: None,
            clip: DrawItem::FULL,
            morph: Some(m),
            border: Some(border),
        }),
        _ => {
            for (flat, _, _, weight, d) in ends {
                if let Some(over) = d.and_then(|d| d.over.as_ref()) {
                    out.push(effect_item(
                        over,
                        matrix,
                        flat.opacity * weight,
                        DrawItem::FULL,
                    ));
                }
            }
        }
    }
}

/// Whether `f`'s mask has an inner glow (baked into the layer that also holds its border).
fn inner_glow(f: &FlatItem) -> bool {
    f.mask
        .as_ref()
        .and_then(|m| m.effects.glow)
        .is_some_and(|g| g.placement != estream_project::GlowPlacement::Outside)
}

/// The border between `a`'s and `b`'s at `w` (an end without one is a border of width 0), and
/// the quad it is drawn on: the item at `matrix` grown by the border's reach. `None` when
/// neither end has a border.
fn morph_border(
    a: &FlatItem,
    b: &FlatItem,
    w: f32,
    matrix: glam::Affine2,
) -> Option<(estream_gpu::MorphBorder, glam::Affine2)> {
    use estream_project::BorderPlacement;
    let border = |f: &FlatItem| {
        f.mask
            .as_ref()
            .and_then(|m| m.effects.border)
            .filter(|b| b.width > 0.0)
    };
    let (ba, bb) = (border(a), border(b));
    let color = |c: Rgba8| {
        let f = |v: u8| f32::from(v) / 255.0;
        [
            srgb_to_linear(f(c.r)),
            srgb_to_linear(f(c.g)),
            srgb_to_linear(f(c.b)),
            f(c.a),
        ]
    };
    // The band (px off the edge) and straight linear color of each end; a missing border is
    // the other's color, see-through, with no width.
    let end =
        |own: Option<estream_project::Border>, other: Option<estream_project::Border>| match own {
            Some(b) => {
                let band = match b.placement {
                    BorderPlacement::Inside => (-b.width, 0.0),
                    BorderPlacement::Center => (-b.width / 2.0, b.width / 2.0),
                    BorderPlacement::Outside => (0.0, b.width),
                };
                Some((band, color(b.color)))
            }
            None => other.map(|o| {
                let [r, g, bl, _] = color(o.color);
                ((0.0, 0.0), [r, g, bl, 0.0])
            }),
        };
    let ((lo_a, hi_a), ca) = end(ba, bb)?;
    let ((lo_b, hi_b), cb) = end(bb, ba)?;
    let mix = |x: f32, y: f32| x + (y - x) * w;
    let (lo, hi) = (mix(lo_a, lo_b), mix(hi_a, hi_b));
    if hi - lo < 0.01 {
        return None;
    }
    let size = Vec2::new(
        matrix.matrix2.x_axis.length(),
        matrix.matrix2.y_axis.length(),
    );
    if size.min_element() < 1.0 {
        return None;
    }
    // Room for the band outside the item, and a pixel for its soft edge.
    let reach = hi.max(0.0) + 2.0;
    let pad = Vec2::splat(reach) / size;
    let quad = matrix
        * glam::Affine2::from_translation(-pad)
        * glam::Affine2::from_scale(Vec2::ONE + 2.0 * pad);
    Some((
        estream_gpu::MorphBorder {
            color: std::array::from_fn(|i| mix(ca[i], cb[i])),
            lo,
            hi,
            pad,
        },
        quad,
    ))
}

/// The items a running scene transition draws over the blended scenes: those leaving with
/// their hide animation, then, in the new scene's order, those moving to their new place and
/// those arriving with their show animation.
fn push_transition_items<'a>(
    ctx: Ctx<'a>,
    t: &TransitionGraph,
    items: &[FlatItem],
    progress: f32,
    out: &mut Vec<DrawItem<'a>>,
) {
    for (i, run) in &t.leaving {
        if let Some(flat) = t.from.get(*i) {
            push_item(ctx, flat, Some(*run), out);
        }
    }
    let eased = t.moves.map_or(progress, |m| m.ease.apply(progress));
    let curved = t.moves.is_some_and(|m| m.curved);
    for (j, b) in items.iter().enumerate() {
        if let Some((i, _)) = t.pairs.iter().find(|p| p.1 == j) {
            if let Some(a) = t.from.get(*i) {
                push_pair(ctx, a, b, eased, curved, out);
            }
        } else if let Some((_, run)) = t.arriving.iter().find(|a| a.0 == j) {
            push_item(ctx, b, Some(*run), out);
        }
    }
}

/// Whether item `i` of the scene being left is drawn over the transition instead of in it.
fn drawn_over_from(t: &TransitionGraph, i: usize) -> bool {
    t.pairs.iter().any(|p| p.0 == i) || t.leaving.iter().any(|l| l.0 == i)
}

/// Whether item `j` of the new scene is drawn over the transition instead of in it.
fn drawn_over_to(t: &TransitionGraph, j: usize) -> bool {
    t.pairs.iter().any(|p| p.1 == j) || t.arriving.iter().any(|a| a.0 == j)
}

/// An item's size on the canvas in pixels (group scaling included).
fn item_size(flat: &FlatItem, source: estream_core::Size) -> Vec2 {
    let m = flat.parent * flat.transform.layout(flat.crop, source).matrix;
    Vec2::new(m.matrix2.x_axis.length(), m.matrix2.y_axis.length())
}

/// What to draw for a source: its filtered frame if it has filters, else its raw frame.
fn source_frame<'a>(
    sources: &'a HashMap<SourceId, SourceSlot>,
    filters: &'a Filters,
    id: SourceId,
) -> Option<(&'a wgpu::BindGroup, estream_core::Size)> {
    match filters.output(id) {
        Some(f) => Some((
            f.binding,
            estream_core::Size::new(f.width as f32, f.height as f32),
        )),
        None => sources
            .get(&id)
            .and_then(|s| s.instance.as_deref())
            .and_then(|s| s.frame())
            .map(|f| (f.binding, f.size)),
    }
}

/// The part of a stinger frame drawn over a canvas: all of it at the canvas's shape, or else
/// its middle, so a 16:9 stinger fills a 9:16 canvas without being squashed.
fn stinger_uv(frame: estream_core::Size, canvas: Vec2) -> (Vec2, Vec2) {
    let cover = estream_core::ItemTransform {
        bounds: canvas,
        ..Default::default()
    };
    match cover.cover_uv(estream_core::Crop::NONE, frame) {
        (min, max) if max.x > min.x => (min, max),
        _ => (Vec2::ZERO, Vec2::ONE),
    }
}

/// A canvas's gradient background, drawn once whenever it or the canvas size changes.
struct CanvasPaint {
    paint: estream_core::Paint,
    size: (u32, u32),
    _texture: estream_gpu::PaintTexture,
    binding: wgpu::BindGroup,
}

impl CanvasPaint {
    /// The gradient stretched over the whole canvas.
    fn item(&self, size: Vec2) -> DrawItem<'_> {
        DrawItem {
            binding: &self.binding,
            matrix: glam::Affine2::from_scale(size),
            uv_min: Vec2::ZERO,
            uv_max: Vec2::ONE,
            opacity: 1.0,
            blend: estream_core::BlendMode::Normal,
            mask: None,
            clip: estream_gpu::DrawItem::FULL,
            morph: None,
            border: None,
        }
    }
}

/// Reuses a cleared `Vec<DrawItem>` allocation with a new lifetime (in-place collect
/// keeps capacity, so steady-state frames don't allocate).
fn reuse<'a>(scratch: &mut Vec<DrawItem<'static>>) -> Vec<DrawItem<'a>> {
    std::mem::take(scratch)
        .into_iter()
        .map(|_| -> DrawItem<'a> { unreachable!("scratch is always empty") })
        .collect()
}

fn recycle(mut items: Vec<DrawItem<'_>>, scratch: &mut Vec<DrawItem<'static>>) {
    items.clear();
    *scratch = items
        .into_iter()
        .map(|_| -> DrawItem<'static> { unreachable!("cleared above") })
        .collect();
}

/// Shader and parameters for a transition kind at `progress`.
fn transition_setup(
    kind: &TransitionKind,
    progress: f32,
) -> (TransitionShader<'_>, TransitionParams) {
    let mut params = TransitionParams {
        progress,
        ..Default::default()
    };
    let shader = match kind {
        // Stingers are drawn as an overlay; Fade is only a fallback.
        TransitionKind::Cut | TransitionKind::Fade | TransitionKind::Stinger { .. } => {
            TransitionShader::Builtin(BuiltinKind::Fade)
        }
        TransitionKind::FadeToColor { color } => {
            params.color = linear_premultiplied(*color);
            TransitionShader::Builtin(BuiltinKind::FadeToColor)
        }
        TransitionKind::Slide { direction } => {
            params.direction = direction.vector();
            TransitionShader::Builtin(BuiltinKind::Slide)
        }
        TransitionKind::Swipe { direction } => {
            params.direction = direction.vector();
            TransitionShader::Builtin(BuiltinKind::Swipe)
        }
        TransitionKind::Wipe {
            direction,
            softness,
        } => {
            params.direction = direction.vector();
            params.softness = softness.clamp(0.0, 1.0);
            TransitionShader::Builtin(BuiltinKind::Wipe)
        }
        TransitionKind::Shader { code } => TransitionShader::Custom(code),
    };
    (shader, params)
}

fn linear_premultiplied(c: Rgba8) -> [f32; 4] {
    let a = c.a as f32 / 255.0;
    let lin = |v: u8| srgb_to_linear(v as f32 / 255.0) * a;
    [lin(c.r), lin(c.g), lin(c.b), a]
}

/// Owns sources and canvas renderers. Used by the video thread and by headless rendering.
pub struct VideoCore {
    gpu: GpuContext,
    compositor: Arc<Compositor>,
    converter: Arc<OutputConverter>,
    gradients: estream_gpu::GradientRenderer,
    /// Fills behind fitted items (Frosted, color, gradient).
    fills: crate::fill::Fills,
    /// Masks and edge effects of masked items.
    masks: crate::masks::Masks,
    registry: SourceRegistry,
    sources: HashMap<SourceId, SourceSlot>,
    canvases: Vec<CanvasSlot>,
    graph: Arc<RenderGraph>,
    scratch: Vec<DrawItem<'static>>,
    scratch_extra: Vec<DrawItem<'static>>,
    /// Items drawn over a running scene transition (moving and animated ones).
    scratch_over: Vec<DrawItem<'static>>,
    transitions: TransitionRenderer,
    filters: Filters,
    progress: Arc<VideoProgress>,
    export: Option<Arc<dyn GpuExport>>,
    /// Render UI previews (sRGB conversion, studio Preview). Off while no UI shows them.
    preview_wanted: bool,
}

impl VideoCore {
    pub fn new(gpu: GpuContext, registry: SourceRegistry) -> Self {
        let compositor = Compositor::new(&gpu);
        Self {
            export: None,
            preview_wanted: true,
            filters: Filters::new(&gpu, compositor.clone()),
            compositor,
            converter: OutputConverter::new(&gpu),
            gradients: estream_gpu::GradientRenderer::new(&gpu),
            fills: crate::fill::Fills::default(),
            masks: crate::masks::Masks::default(),
            transitions: TransitionRenderer::new(&gpu),
            gpu,
            registry,
            sources: HashMap::new(),
            canvases: Vec::new(),
            graph: Arc::new(RenderGraph::default()),
            scratch: Vec::new(),
            scratch_extra: Vec::new(),
            scratch_over: Vec::new(),
            progress: Arc::new(VideoProgress::new(EngineClock::new())),
        }
    }

    /// Lets hardware encoders take frames on the GPU (see [`GpuExport`]).
    pub fn set_gpu_export(&mut self, export: Option<Arc<dyn GpuExport>>) {
        self.export = export;
    }

    /// Where the video loop is, for the stall watchdog.
    pub(crate) fn progress(&self) -> Arc<VideoProgress> {
        self.progress.clone()
    }

    /// Studio-mode Preview outputs of canvases that have one.
    pub fn preview_outputs(&self) -> Vec<Arc<CanvasOutput>> {
        self.canvases
            .iter()
            .filter_map(|c| c.preview.as_ref().map(|p| p.output.clone()))
            .collect()
    }

    pub fn gpu(&self) -> &GpuContext {
        &self.gpu
    }

    pub fn outputs(&self) -> Vec<Arc<CanvasOutput>> {
        self.canvases.iter().map(|c| c.output.clone()).collect()
    }

    /// Status and current frame size of every source.
    pub fn statuses(&self) -> HashMap<SourceId, SourceInfo> {
        self.sources
            .iter()
            .map(|(id, s)| {
                let size = s
                    .instance
                    .as_deref()
                    .and_then(|i| i.frame())
                    .map(|f| f.size);
                (
                    *id,
                    SourceInfo {
                        // Live status from the source unless its settings failed to apply.
                        status: match (&s.status, s.instance.as_deref()) {
                            (SourceStatus::Error(_), _) | (_, None) => s.status.clone(),
                            (_, Some(instance)) => instance.status(),
                        },
                        size,
                        frame_rate: s.instance.as_deref().and_then(|i| i.frame_rate()),
                        drawn: source_frame(&self.sources, &self.filters, *id).map(|f| f.1),
                    },
                )
            })
            .collect()
    }

    /// Reconciles sources and canvases with `graph`. Allocates only when something changed.
    pub fn sync(&mut self, graph: Arc<RenderGraph>, now: Timestamp) {
        self.sources
            .retain(|id, _| graph.sources.iter().any(|s| s.id == *id));
        for def in &graph.sources {
            let ctx = SourceContext {
                gpu: &self.gpu,
                compositor: &self.compositor,
                gradients: &self.gradients,
                source: def.id,
            };
            // Audio-only types (microphones…) have no video part.
            if self.registry.get(&def.kind).is_some_and(|t| !t.has_video()) {
                self.sources.remove(&def.id);
                continue;
            }
            match self.sources.get_mut(&def.id) {
                Some(slot) if slot.kind == def.kind => {
                    if slot.settings != def.settings {
                        slot.settings = def.settings.clone();
                        if let Some(instance) = &mut slot.instance {
                            slot.status = match instance.update(&ctx, &def.settings) {
                                Ok(()) => instance.status(),
                                Err(e) => SourceStatus::Error(e.to_string()),
                            };
                        }
                    }
                }
                _ => {
                    let (instance, status) =
                        match self.registry.create(&def.kind, &ctx, &def.settings) {
                            Ok(instance) => {
                                let status = instance.status();
                                (Some(instance), status)
                            }
                            Err(crate::source::SourceError::UnknownKind(kind)) => (
                                None,
                                SourceStatus::Unavailable(format!(
                                    "source type '{kind}' is not installed"
                                )),
                            ),
                            Err(crate::source::SourceError::Unavailable(reason)) => {
                                (None, SourceStatus::Unavailable(reason))
                            }
                            Err(e) => (None, SourceStatus::Error(e.to_string())),
                        };
                    if !matches!(status, SourceStatus::Active | SourceStatus::Off) {
                        tracing::warn!(source = %def.name, ?status, "source not active");
                    }
                    self.sources.insert(
                        def.id,
                        SourceSlot {
                            kind: def.kind.clone(),
                            settings: def.settings.clone(),
                            instance,
                            status,
                        },
                    );
                }
            }
        }

        let mut old = std::mem::take(&mut self.canvases);
        for cg in &graph.canvases {
            let slot = match old.iter().position(|c| c.output.id == cg.id) {
                Some(i) => {
                    let mut slot = old.swap_remove(i);
                    if slot.output.width != cg.width || slot.output.height != cg.height {
                        slot = self.create_canvas(cg, now);
                    } else if slot.clock.rate() != cg.fps {
                        slot.clock = FrameClock::new(cg.fps, now);
                    }
                    slot.background = background(cg);
                    slot
                }
                // A source's own output runs in step with the first canvas: sources and their
                // filters are drawn once for both.
                None => {
                    let first = self.canvases.first().filter(|_| cg.hidden);
                    let start = first.map_or(now, |c| c.clock.next_deadline().max(now));
                    self.create_canvas(cg, start)
                }
            };
            let mut slot = slot;
            slot.paint = self.canvas_paint(cg, slot.paint.take());
            match (&cg.preview, &slot.preview) {
                (Some(_), None) => slot.preview = Some(self.create_preview(cg)),
                (None, Some(_)) => slot.preview = None,
                _ => {}
            }
            // Compile custom transition shaders before the first frame needs them.
            if let Some(t) = &cg.transition
                && let TransitionKind::Shader { code } = &t.kind
            {
                self.transitions.prepare_custom(&self.gpu, code);
            }
            self.canvases.push(slot);
        }
        self.filters.sync(&self.gpu, &graph.sources);
        self.fills.sync(
            &self.gpu,
            &self.compositor,
            &self.gradients,
            self.filters.renderer_mut(),
            &graph,
        );
        self.masks.sync(&graph);
        self.graph = graph;
    }

    /// Keeps `current` when it still matches the canvas's gradient and size, else draws it anew.
    fn canvas_paint(&self, cg: &CanvasGraph, current: Option<CanvasPaint>) -> Option<CanvasPaint> {
        let paint = cg.background_paint.as_ref().filter(|p| p.is_gradient())?;
        let size = (cg.width, cg.height);
        if let Some(c) = current.filter(|c| c.paint == *paint && c.size == size) {
            return Some(c);
        }
        let texture = self.gradients.render(&self.gpu, paint, cg.width, cg.height);
        let binding = self
            .compositor
            .create_source_binding(&self.gpu, &texture.view);
        Some(CanvasPaint {
            paint: paint.clone(),
            size,
            _texture: texture,
            binding,
        })
    }

    fn create_preview(&self, cg: &CanvasGraph) -> StudioPreview {
        let output = CanvasOutput::new(&self.gpu, cg.id, cg.width, cg.height, false);
        let output = Arc::new(output);
        let preview_views =
            std::array::from_fn(|i| estream_gpu::preview_target_view(&output.slots[i].preview));
        StudioPreview {
            renderer: CanvasRenderer::new(&self.gpu, self.compositor.clone()),
            output,
            composite: Composite::new(&self.gpu, &self.converter, cg.width, cg.height),
            preview_views,
            sequence: 0,
            pending: None,
        }
    }

    fn create_canvas(&self, cg: &CanvasGraph, now: Timestamp) -> CanvasSlot {
        let output = CanvasOutput::new(&self.gpu, cg.id, cg.width, cg.height, cg.hidden);
        let output = Arc::new(output);
        let preview_views =
            std::array::from_fn(|i| estream_gpu::preview_target_view(&output.slots[i].preview));
        CanvasSlot {
            renderer: CanvasRenderer::new(&self.gpu, self.compositor.clone()),
            clock: FrameClock::new(cg.fps, now),
            output,
            composite: None,
            preview_views,
            sequence: 0,
            background: background(cg),
            paint: None,
            readbacks: Vec::new(),
            gpu_rings: Vec::new(),
            from_renderer: None,
            over_renderer: None,
            transition_targets: None,
            preview: None,
            drawn: false,
            preview_due: false,
            direct_inputs: Vec::new(),
            direct: None,
        }
    }

    /// Earliest frame deadline across canvases.
    pub fn next_deadline(&self) -> Option<Timestamp> {
        self.canvases.iter().map(|c| c.clock.next_deadline()).min()
    }

    /// Advances every source to `now`.
    pub fn tick_sources(&mut self, encoder: &mut wgpu::CommandEncoder, now: Timestamp) {
        for (id, slot) in &mut self.sources {
            if let Some(instance) = &mut slot.instance {
                self.progress.enter_source(*id);
                let ctx = SourceContext {
                    gpu: &self.gpu,
                    compositor: &self.compositor,
                    gradients: &self.gradients,
                    source: *id,
                };
                instance.tick(&ctx, encoder, now);
            }
        }
        // Video filters run on the fresh source frames.
        self.progress.enter(Stage::Filters);
        let Self {
            gpu,
            compositor,
            sources,
            filters,
            fills,
            masks,
            graph,
            ..
        } = self;
        filters.run(gpu, encoder, now.0 as f32 / 1e9, |id| {
            let frame = sources.get(&id)?.instance.as_deref()?.frame()?;
            Some(FilterOutput {
                binding: frame.binding,
                width: frame.size.width.round().max(1.0) as u32,
                height: frame.size.height.round().max(1.0) as u32,
                texture: None,
            })
        });
        // Frosted fills blur this frame's (filtered) pictures.
        fills.run(gpu, encoder, filters.renderer(), |id| {
            source_frame(sources, filters, id)
        });
        // Masks bake for the size items have on the canvas now.
        masks.update(gpu, compositor, graph, |flat| {
            let (_, size) = source_frame(sources, filters, flat.source)?;
            Some(item_size(flat, size))
        });
    }

    /// Renders canvas `index` for the frame at `now` into its next output slot (and the
    /// studio Preview, if on). Returns the program slot used.
    fn render_canvas(
        &mut self,
        index: usize,
        encoder: &mut wgpu::CommandEncoder,
        now: Timestamp,
    ) -> usize {
        let Self {
            gpu,
            compositor,
            converter,
            sources,
            canvases,
            graph,
            scratch,
            scratch_extra,
            scratch_over,
            transitions,
            filters,
            fills,
            masks,
            preview_wanted,
            ..
        } = self;
        let preview_wanted = *preview_wanted;
        let canvas = &mut canvases[index];
        let Some(cg) = graph.canvases.iter().find(|c| c.id == canvas.output.id) else {
            return 0;
        };
        let size = Vec2::new(cg.width as f32, cg.height as f32);
        let slot = ((canvas.sequence + 1) % OUTPUT_RING as u64) as usize;

        let ctx = Ctx {
            sources,
            filters,
            fills,
            masks,
            canvas: size,
            now,
        };
        let mut items = reuse(scratch);
        if let Some(p) = &canvas.paint {
            items.push(p.item(size));
        }
        let running = cg
            .transition
            .as_ref()
            .and_then(|t| t.progress(now).map(|p| (t, p)));
        // Items that move or play their own animation are drawn over the scene transition.
        let mut over = reuse(scratch_over);
        if let Some((t, progress)) = running {
            push_transition_items(ctx, t, &cg.items, progress, &mut over);
        }
        // Stinger: the outgoing scene until the switch point, then the program scene, with
        // the stinger video covering the canvas on top. One normal render pass.
        let stinger = running.and_then(|(t, _)| t.overlay.map(|o| (t, o)));
        match stinger {
            Some((t, (overlay, point))) => {
                let before = now.0.saturating_sub(t.start.0) < point;
                if before {
                    push_items(ctx, &t.from, |i| drawn_over_from(t, i), &mut items);
                } else {
                    push_items(ctx, &cg.items, |j| drawn_over_to(t, j), &mut items);
                }
                items.append(&mut over); // under the stinger
                if let Some((binding, frame)) = source_frame(sources, filters, overlay) {
                    let (uv_min, uv_max) = stinger_uv(frame, size);
                    items.push(DrawItem {
                        binding,
                        matrix: glam::Affine2::from_scale(size),
                        uv_min,
                        uv_max,
                        opacity: 1.0,
                        blend: estream_core::BlendMode::Normal,
                        mask: None,
                        clip: estream_gpu::DrawItem::FULL,
                        morph: None,
                        border: None,
                    });
                }
            }
            None => match running {
                Some((t, _)) => push_items(ctx, &cg.items, |j| drawn_over_to(t, j), &mut items),
                None => push_items(ctx, &cg.items, |_| false, &mut items),
            },
        }
        let running = if stinger.is_some() { None } else { running };
        // Single-source pass-through: one source frame covering the whole canvas 1:1 with nothing
        // else and no transition is converted directly (over the background, as the composite
        // would draw it), skipping the composite into the 16-bit canvas.
        let was_direct = canvas.direct.take().is_some();
        if running.is_none()
            && stinger.is_none()
            && canvas.paint.is_none()
            && let [only] = cg.items.as_slice()
            && let [drawn] = items.as_slice()
            && covers_canvas(drawn, size)
            && filters.output(only.source).is_none()
            && let Some(view) = sources
                .get(&only.source)
                .and_then(|s| s.instance.as_deref())
                .and_then(|s| s.direct_view())
            && (view.texture().width(), view.texture().height()) == (cg.width, cg.height)
        {
            let c = canvas.background;
            let bg = [c.r as f32, c.g as f32, c.b as f32, c.a as f32];
            let index = match canvas.direct_inputs.iter().position(|(v, _)| v == view) {
                Some(i) => {
                    converter.set_background(gpu, &mut canvas.direct_inputs[i].1, bg);
                    i
                }
                None => {
                    // A capture ring has a few textures; older ones (from a resized ring) go.
                    if canvas.direct_inputs.len() >= DIRECT_INPUTS {
                        canvas.direct_inputs.remove(0);
                    }
                    let input = converter.create_source_input(gpu, view, bg);
                    canvas.direct_inputs.push((view.clone(), input));
                    canvas.direct_inputs.len() - 1
                }
            };
            canvas.direct = Some(index);
        } else {
            canvas.direct_inputs.clear();
        }
        if was_direct != canvas.direct.is_some() {
            tracing::info!(canvas = ?canvas.output.id, direct = canvas.direct.is_some(), "single-source pass-through");
        }
        // The 16-bit canvases are made the first time this canvas is composited.
        let composite = match canvas.direct {
            Some(_) => None,
            None => Some(
                &*canvas
                    .composite
                    .get_or_insert_with(|| Composite::new(gpu, converter, cg.width, cg.height)),
            ),
        };
        match (running, composite) {
            (Some((t, progress)), Some(composite)) => {
                // Outgoing scene → scratch A, program scene → scratch B, then blend.
                let targets = match &mut canvas.transition_targets {
                    Some(targets) if targets.width == cg.width && targets.height == cg.height => {
                        targets
                    }
                    other => other.insert(transitions.create_targets(gpu, cg.width, cg.height)),
                };
                let from_renderer = canvas
                    .from_renderer
                    .get_or_insert_with(|| CanvasRenderer::new(gpu, compositor.clone()));
                let mut from = reuse(scratch_extra);
                if let Some(p) = &canvas.paint {
                    from.push(p.item(size));
                }
                push_items(ctx, &t.from, |i| drawn_over_from(t, i), &mut from);
                from_renderer.render(
                    gpu,
                    encoder,
                    &targets.from_view,
                    size,
                    canvas.background,
                    &from,
                );
                recycle(from, scratch_extra);
                canvas.renderer.render(
                    gpu,
                    encoder,
                    &targets.to_view,
                    size,
                    canvas.background,
                    &items,
                );
                let (shader, params) = transition_setup(&t.kind, progress);
                transitions.render(
                    gpu,
                    encoder,
                    targets,
                    &composite.views[slot],
                    &shader,
                    &params,
                );
                if !over.is_empty() {
                    canvas
                        .over_renderer
                        .get_or_insert_with(|| CanvasRenderer::new(gpu, compositor.clone()))
                        .render_over(gpu, encoder, &composite.views[slot], size, &over);
                }
            }
            (None, Some(composite)) => canvas.renderer.render(
                gpu,
                encoder,
                &composite.views[slot],
                size,
                canvas.background,
                &items,
            ),
            // Pass-through: the conversions read the source frame.
            _ => {}
        }
        recycle(over, scratch_over);
        // Left alone while no UI shows it, or while the UI is still copying this slot.
        canvas.drawn = preview_wanted && !cg.hidden && canvas.output.preview_free(slot);
        canvas.preview_due = canvas.drawn;
        recycle(items, scratch);

        // Studio Preview (UI only).
        if preview_wanted && let (Some(preview), Some(flats)) = (&mut canvas.preview, &cg.preview) {
            let pslot = ((preview.sequence + 1) % OUTPUT_RING as u64) as usize;
            let mut items = reuse(scratch_extra);
            if let Some(p) = &canvas.paint {
                items.push(p.item(size));
            }
            push_items(ctx, flats, |_| false, &mut items);
            preview.renderer.render(
                gpu,
                encoder,
                &preview.composite.views[pslot],
                size,
                canvas.background,
                &items,
            );
            recycle(items, scratch_extra);
            let drawn = preview.output.preview_free(pslot);
            if drawn {
                converter.to_srgb(
                    encoder,
                    &preview.composite.inputs[pslot],
                    &preview.preview_views[pslot],
                );
            }
            preview.pending = Some((pslot, drawn));
        }
        slot
    }

    /// Whether canvas `id` has been composited (and so holds its 16-bit canvases): false while
    /// it only ever passed one source through.
    pub fn is_composited(&self, id: CanvasId) -> bool {
        self.canvases
            .iter()
            .any(|c| c.output.id == id && c.composite.is_some())
    }

    /// Renders every canvas once at `now` (ignoring frame clocks) and waits for the GPU.
    /// Used for headless rendering, tests and screenshots.
    pub fn render_now(&mut self, now: Timestamp) -> Vec<Arc<CanvasOutput>> {
        let mut encoder = self.gpu.device.create_command_encoder(&Default::default());
        self.tick_sources(&mut encoder, now);
        // Headless renders show masks right away rather than a frame later.
        self.masks.settle(
            &self.gpu,
            &self.compositor,
            std::time::Duration::from_secs(10),
        );
        let slots: Vec<usize> = (0..self.canvases.len())
            .map(|i| {
                let slot = self.render_canvas(i, &mut encoder, now);
                self.finish_preview(i, slot, &mut encoder);
                slot
            })
            .collect();
        self.gpu.queue.submit([encoder.finish()]);
        let frame = self.frame_submitted();
        let _ = self.gpu.device.poll(wgpu::PollType::wait_indefinitely());
        for (canvas, slot) in self.canvases.iter_mut().zip(slots) {
            canvas.sequence += 1;
            let ready = if canvas.drawn { frame } else { 0 };
            canvas.output.publish(canvas.sequence, slot, now, ready);
            canvas.output.stats.rendered.fetch_add(1, Ordering::Relaxed);
            if let Some(preview) = &mut canvas.preview {
                preview.publish(now, frame);
            }
        }
        self.outputs()
    }

    /// After the submit that drew previews: the value the UI waits for before copying them
    /// (any non-zero value when the UI shares the engine's device).
    fn frame_submitted(&self) -> u64 {
        self.gpu
            .bridge
            .as_ref()
            .map_or(1, |bridge| bridge.frame_submitted())
    }

    /// Records NV12 conversion + readback for the CPU encoders attached to canvas `i`: one
    /// conversion per frame size they ask for, skipped when none of them takes this frame.
    fn record_readback(
        &mut self,
        i: usize,
        slot: usize,
        consumers: &[VideoConsumer],
        encoder: &mut wgpu::CommandEncoder,
        tick: FrameTick,
    ) {
        let Self {
            gpu,
            converter,
            canvases,
            export,
            ..
        } = self;
        let canvas = &mut canvases[i];
        let export = export.as_deref();
        let id = canvas.output.id;
        let source = (canvas.output.width, canvas.output.height);
        let size_of = |c: &VideoConsumer| c.format.size(source.0, source.1);
        // Rings nobody asks for any more (or made for another canvas size) go.
        canvas.readbacks.retain(|r| {
            consumers
                .iter()
                .any(|c| c.wants(id, source, (r.width, r.height), false, export))
                && r.source == source
        });
        for c in consumers
            .iter()
            .filter(|c| c.canvas == id && !c.takes_gpu(export))
        {
            let size = size_of(c);
            if !canvas.readbacks.iter().any(|r| (r.width, r.height) == size)
                && let Some(ring) = ReadbackRing::new(gpu, converter, source, size)
            {
                canvas.readbacks.push(ring);
            }
        }
        let Some(input) = convert_input(
            canvas.direct,
            &canvas.direct_inputs,
            canvas.composite.as_ref(),
            slot,
        ) else {
            return;
        };
        let mut preview = canvas.preview_due.then(|| &canvas.preview_views[slot]);
        for ring in &mut canvas.readbacks {
            let size = (ring.width, ring.height);
            let due = consumers
                .iter()
                .any(|c| c.wants(id, source, size, false, export) && c.format.takes(tick));
            if due
                && !ring.record(
                    converter,
                    ConvertFrom {
                        input,
                        preview: &mut preview,
                    },
                    encoder,
                    tick,
                )
            {
                canvas
                    .output
                    .stats
                    .encoder_dropped
                    .fetch_add(1, Ordering::Relaxed);
            }
        }
        canvas.preview_due = preview.is_some();
    }

    /// Records NV12 conversion into GPU ring slots for the GPU consumers attached to canvas
    /// `i`, one ring per frame size. If a size's planes can't be created, its consumers fall
    /// back to CPU frames.
    fn record_gpu(
        &mut self,
        i: usize,
        slot: usize,
        consumers: &[VideoConsumer],
        encoder: &mut wgpu::CommandEncoder,
        tick: FrameTick,
    ) {
        let Self {
            gpu,
            converter,
            canvases,
            export,
            ..
        } = self;
        let canvas = &mut canvases[i];
        let id = canvas.output.id;
        let Some(export) = export.as_deref() else {
            canvas.gpu_rings.clear();
            return;
        };
        let source = (canvas.output.width, canvas.output.height);
        canvas.gpu_rings.retain(|r| {
            consumers
                .iter()
                .any(|c| c.wants(id, source, (r.width, r.height), true, Some(export)))
                && r.source == source
        });
        for c in consumers
            .iter()
            .filter(|c| c.canvas == id && c.takes_gpu(Some(export)))
        {
            let size = c.format.size(source.0, source.1);
            if canvas.gpu_rings.iter().any(|r| (r.width, r.height) == size) {
                continue;
            }
            match GpuRing::new(gpu, export, converter, source, size) {
                Some(ring) => canvas.gpu_rings.push(ring),
                None => {
                    tracing::warn!(
                        width = size.0,
                        height = size.1,
                        "GPU frames unavailable at this size; encoders use CPU frames"
                    );
                    for c in consumers
                        .iter()
                        .filter(|c| c.wants(id, source, size, true, Some(export)))
                    {
                        c.gpu.store(false, Ordering::Relaxed);
                    }
                }
            }
        }
        let Some(input) = convert_input(
            canvas.direct,
            &canvas.direct_inputs,
            canvas.composite.as_ref(),
            slot,
        ) else {
            return;
        };
        let mut preview = canvas.preview_due.then(|| &canvas.preview_views[slot]);
        for ring in &mut canvas.gpu_rings {
            let size = (ring.width, ring.height);
            let due = consumers
                .iter()
                .any(|c| c.wants(id, source, size, true, Some(export)) && c.format.takes(tick));
            if due
                && !ring.record(
                    gpu,
                    export,
                    converter,
                    ConvertFrom {
                        input,
                        preview: &mut preview,
                    },
                    encoder,
                    tick,
                )
            {
                canvas
                    .output
                    .stats
                    .encoder_dropped
                    .fetch_add(1, Ordering::Relaxed);
            }
        }
        canvas.preview_due = preview.is_some();
    }

    /// Draws canvas `i`'s preview if no encoder conversion drew it this frame.
    fn finish_preview(&mut self, i: usize, slot: usize, encoder: &mut wgpu::CommandEncoder) {
        let canvas = &mut self.canvases[i];
        if std::mem::take(&mut canvas.preview_due) {
            let Some(input) = convert_input(
                canvas.direct,
                &canvas.direct_inputs,
                canvas.composite.as_ref(),
                slot,
            ) else {
                return;
            };
            self.converter
                .to_srgb(encoder, input, &canvas.preview_views[slot]);
        }
    }

    /// Renders all canvases whose deadline has passed. Returns how many rendered.
    fn render_due(&mut self, now: Timestamp, consumers: &[VideoConsumer]) -> usize {
        let started = Instant::now();
        let mut encoder = self.gpu.device.create_command_encoder(&Default::default());
        self.tick_sources(&mut encoder, now);
        self.progress.enter(Stage::Render);
        // Up to 64 canvases are tracked in fixed arrays to stay allocation-free.
        let mut ticks = [None::<(FrameTick, usize)>; 64];
        let count = self.canvases.len().min(ticks.len());
        for (i, due) in ticks.iter_mut().enumerate().take(count) {
            if self.canvases[i].clock.next_deadline() <= now {
                let tick = self.canvases[i].clock.advance(now);
                let slot = self.render_canvas(i, &mut encoder, tick.timestamp);
                *due = Some((tick, slot));
                self.progress.enter(Stage::Convert);
                self.record_readback(i, slot, consumers, &mut encoder, tick);
                self.record_gpu(i, slot, consumers, &mut encoder, tick);
                self.finish_preview(i, slot, &mut encoder);
                self.progress.enter(Stage::Render);
            }
        }
        self.progress.enter(Stage::Submit);
        self.gpu.queue.submit([encoder.finish()]);
        let frame = self.frame_submitted();
        self.progress.enter(Stage::Poll);
        for ring in self.canvases.iter_mut().flat_map(|c| &mut c.readbacks) {
            ring.request_map();
        }
        let _ = self.gpu.device.poll(wgpu::PollType::Poll);
        self.progress.enter(Stage::Deliver);
        let export = self.export.as_deref();
        // One fence signal after the submit covers every canvas's GPU frame.
        let ready = export
            .filter(|_| {
                self.canvases
                    .iter()
                    .any(|c| c.gpu_rings.iter().any(GpuRing::has_pending))
            })
            .map(|e| e.signal_ready(&self.gpu));
        for canvas in &mut self.canvases {
            for ring in &mut canvas.readbacks {
                ring.deliver(
                    consumers,
                    canvas.output.id,
                    export,
                    &canvas.output.stats.encoder_dropped,
                );
            }
            let (Some(export), Some(ready)) = (export, ready) else {
                continue;
            };
            for ring in &mut canvas.gpu_rings {
                ring.deliver(
                    consumers,
                    canvas.output.id,
                    export,
                    ready,
                    &canvas.output.stats.encoder_dropped,
                );
            }
        }
        let elapsed = started.elapsed().as_nanos() as u64;
        self.progress.end_frame();
        let mut rendered = 0;
        for (canvas, due) in self.canvases.iter_mut().zip(ticks) {
            if let Some((tick, slot)) = due {
                rendered += 1;
                canvas.sequence += 1;
                let ready = if canvas.drawn { frame } else { 0 };
                canvas
                    .output
                    .publish(canvas.sequence, slot, tick.timestamp, ready);
                if let Some(preview) = &mut canvas.preview {
                    preview.publish(tick.timestamp, frame);
                }
                let stats = &canvas.output.stats;
                stats.rendered.fetch_add(1, Ordering::Relaxed);
                stats.lagged.fetch_add(tick.skipped, Ordering::Relaxed);
                stats.last_render_ns.store(elapsed, Ordering::Relaxed);
                if tick.skipped > 0 {
                    tracing::debug!(canvas = ?canvas.output.id, skipped = tick.skipped, "frames lagged");
                }
            }
        }
        rendered
    }
}

fn background(cg: &CanvasGraph) -> wgpu::Color {
    let c = cg.background;
    let lin = |v: u8| srgb_to_linear(v as f32 / 255.0) as f64;
    let a = c.a as f64 / 255.0;
    // Premultiplied, like the rest of the canvas.
    wgpu::Color {
        r: lin(c.r) * a,
        g: lin(c.g) * a,
        b: lin(c.b) * a,
        a,
    }
}

/// Callbacks from the video thread to the engine's shared state.
pub(crate) trait VideoSink: Send + Sync + 'static {
    fn graph(&self) -> Arc<RenderGraph>;
    fn publish(&self, outputs: Vec<Arc<CanvasOutput>>, statuses: HashMap<SourceId, SourceInfo>);
    fn publish_previews(&self, previews: Vec<Arc<CanvasOutput>>);
    fn shutdown_requested(&self) -> &AtomicBool;
    fn consumers(&self) -> Arc<Vec<VideoConsumer>>;
    fn preview_wanted(&self) -> bool;
}

/// Main loop of the video thread.
pub(crate) fn run(mut core: VideoCore, clock: EngineClock, sink: Arc<dyn VideoSink>) {
    let mut revision = u64::MAX;
    let mut last_statuses = HashMap::new();
    let mut statuses_checked = Instant::now();
    let progress = core.progress();
    let _finished = FinishGuard(progress.clone());
    while !sink.shutdown_requested().load(Ordering::Acquire) {
        let graph = sink.graph();
        let changed = graph.revision != revision;
        if changed {
            progress.enter(Stage::Sync);
            revision = graph.revision;
            core.sync(graph, clock.now());
            sink.publish_previews(core.preview_outputs());
        }
        // Sources change state on their own (devices connect, windows close,
        // frame sizes change), so re-check a few times per second.
        if changed || statuses_checked.elapsed() >= Duration::from_millis(250) {
            statuses_checked = Instant::now();
            progress.enter(Stage::Publish);
            let statuses = core.statuses();
            if changed || statuses != last_statuses {
                sink.publish(core.outputs(), statuses.clone());
                last_statuses = statuses;
            }
        }
        let Some(deadline) = core.next_deadline() else {
            progress.enter(Stage::Idle);
            std::thread::sleep(Duration::from_millis(5));
            continue;
        };
        progress.enter(Stage::Wait);
        wait_until(&clock, deadline);
        core.preview_wanted = sink.preview_wanted();
        core.render_due(clock.now(), &sink.consumers());
    }
    // Let in-flight GPU work finish before resources drop.
    progress.enter(Stage::Shutdown);
    let _ = core.gpu.device.poll(wgpu::PollType::wait_indefinitely());
}

#[cfg(test)]
mod tests {
    use super::stinger_uv;
    use estream_core::Size;
    use glam::Vec2;

    #[test]
    fn a_stinger_covers_a_canvas_of_another_shape_without_stretching() {
        // Same shape: the whole frame.
        let (min, max) = stinger_uv(Size::new(1920.0, 1080.0), Vec2::new(1280.0, 720.0));
        assert!(min.abs_diff_eq(Vec2::ZERO, 1e-5) && max.abs_diff_eq(Vec2::ONE, 1e-5));
        // 16:9 on 9:16: the full height and the middle of the width, at 9:16.
        let (min, max) = stinger_uv(Size::new(1920.0, 1080.0), Vec2::new(1080.0, 1920.0));
        assert!((min.y, max.y) == (0.0, 1.0));
        let width = (max.x - min.x) * 1920.0;
        assert!((width / 1080.0 - 1080.0 / 1920.0).abs() < 1e-4);
        assert!((min.x + max.x - 1.0).abs() < 1e-5, "centered");
        // No frame yet: the whole (empty) texture rather than nothing.
        assert_eq!(
            stinger_uv(Size::new(0.0, 0.0), Vec2::new(1080.0, 1920.0)),
            (Vec2::ZERO, Vec2::ONE)
        );
    }
}
