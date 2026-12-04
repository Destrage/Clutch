//! Delivers canvas frames to encoders without ever stalling the video thread.
//!
//! CPU consumers get NV12 in CPU memory: conversion and copies are recorded with the
//! frame, buffers are mapped asynchronously, and frames that can't be taken (no free
//! buffer, consumer queue full) are dropped and counted. GPU consumers (hardware
//! encoders, when a [`crate::GpuExport`] is configured) get the NV12 planes on the GPU
//! instead; see [`GpuRing`].

use crate::frame_clock::FrameTick;
use crate::gpu_export::{ExportPlanes, GpuExport, GpuFrame};
use crossbeam_channel::{Receiver, Sender, TrySendError};
use estream_core::{CanvasId, Timestamp};
use estream_gpu::{ConvertInput, ConvertScale, GpuContext, Nv12Target, OutputConverter, wgpu};
use std::collections::VecDeque;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU8, AtomicU64, Ordering};

/// One NV12 frame. CPU frames hold `height` rows of Y (`width` bytes each), then
/// `height / 2` rows of interleaved CbCr (`width` bytes each); GPU frames hold no
/// bytes and carry [`VideoFrame::gpu`] instead.
pub struct VideoFrame {
    pub timestamp: Timestamp,
    pub width: u32,
    pub height: u32,
    pub data: Vec<u8>,
    /// Set for frames left on the GPU.
    pub gpu: Option<GpuFrame>,
    recycle: Option<Sender<Vec<u8>>>,
}

impl VideoFrame {
    /// A standalone frame from tightly packed NV12 data (not pooled), e.g. for tests.
    pub fn from_nv12(timestamp: Timestamp, width: u32, height: u32, data: Vec<u8>) -> Self {
        debug_assert_eq!(data.len(), (width * height * 3 / 2) as usize);
        Self {
            timestamp,
            width,
            height,
            data,
            gpu: None,
            recycle: None,
        }
    }

    /// A frame whose NV12 planes stay on the GPU.
    pub fn from_gpu(timestamp: Timestamp, width: u32, height: u32, gpu: GpuFrame) -> Self {
        Self {
            timestamp,
            width,
            height,
            data: Vec::new(),
            gpu: Some(gpu),
            recycle: None,
        }
    }

    pub fn y(&self) -> &[u8] {
        &self.data[..(self.width * self.height) as usize]
    }

    pub fn uv(&self) -> &[u8] {
        &self.data[(self.width * self.height) as usize..]
    }
}

impl Drop for VideoFrame {
    fn drop(&mut self) {
        // Return the buffer to the pool so steady-state delivery doesn't allocate.
        if let Some(tx) = &self.recycle {
            let _ = tx.try_send(std::mem::take(&mut self.data));
        }
    }
}

impl std::fmt::Debug for VideoFrame {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(
            f,
            "VideoFrame({}x{} @ {:?})",
            self.width, self.height, self.timestamp
        )
    }
}

/// The size and rate an encoder takes a canvas at. Scaling happens in the GPU conversion
/// pass and skipped frames are never converted, so neither costs CPU time.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct FrameFormat {
    /// Fit the canvas's shorter side to this many pixels (never larger than the canvas);
    /// `None` keeps the canvas size.
    pub short_side: Option<u32>,
    /// Take one frame per `step` ticks of the canvas clock (1 = every frame, 2 = half the
    /// fps).
    pub step: u32,
}

impl Default for FrameFormat {
    fn default() -> Self {
        Self {
            short_side: None,
            step: 1,
        }
    }
}

impl FrameFormat {
    /// The frame size for a `width` × `height` canvas: the aspect ratio kept, both sides
    /// even, e.g. 1920 × 1080 at 720 → 1280 × 720 and at 480 → 854 × 480.
    pub fn size(&self, width: u32, height: u32) -> (u32, u32) {
        let short = width.min(height);
        match self.short_side {
            Some(s) if s > 0 && s < short => {
                let k = s as f64 / short as f64;
                let even = |v: u32| (((v as f64 * k) / 2.0).round() as u32 * 2).max(2);
                (even(width), even(height))
            }
            _ => (width, height),
        }
    }

    /// Whether the canvas frame of `tick` goes to this consumer: the first frame rendered in
    /// each run of `step` clock ticks. A canvas that falls behind skips ticks, so taking
    /// only ticks that are multiples of `step` could starve the encoder (a canvas managing
    /// every other tick may only ever land on odd ones).
    pub fn takes(&self, tick: FrameTick) -> bool {
        let step = self.step.max(1) as u64;
        let index = tick.index;
        // The frame rendered before this one.
        match index.checked_sub(tick.skipped + 1) {
            Some(previous) => index / step != previous / step,
            None => true,
        }
    }
}

/// A registered encoder input for one canvas.
#[derive(Clone)]
pub struct VideoConsumer {
    pub id: u64,
    pub canvas: CanvasId,
    pub tx: Sender<VideoFrame>,
    /// Wants GPU frames. The consumer clears it to fall back to CPU frames.
    pub gpu: Arc<AtomicBool>,
    pub format: FrameFormat,
}

impl VideoConsumer {
    /// Whether this consumer gets GPU frames from `export`.
    pub(crate) fn takes_gpu(&self, export: Option<&dyn GpuExport>) -> bool {
        export.is_some() && self.gpu.load(Ordering::Relaxed)
    }

    /// Whether this consumer takes frames of `size` from a canvas of `source` size, from
    /// the GPU ring (`gpu`) or the readback ring.
    pub(crate) fn wants(
        &self,
        canvas: CanvasId,
        source: (u32, u32),
        size: (u32, u32),
        gpu: bool,
        export: Option<&dyn GpuExport>,
    ) -> bool {
        self.canvas == canvas
            && self.takes_gpu(export) == gpu
            && self.format.size(source.0, source.1) == size
    }
}

const IDLE: u8 = 0;
const IN_FLIGHT: u8 = 1;
const MAPPED: u8 = 2;
const FAILED: u8 = 3;

struct Slot {
    target: Nv12Target,
    buffer: wgpu::Buffer,
    state: Arc<AtomicU8>,
}

/// Per-canvas ring of NV12 readback buffers.
pub(crate) struct ReadbackRing {
    pub width: u32,
    pub height: u32,
    pub source: (u32, u32),
    scale: Scale,
    slots: Vec<Slot>,
    /// Slots awaiting delivery, oldest first, with the frame's clock tick.
    pending: VecDeque<(usize, FrameTick)>,
    /// The slot recorded this tick, mapped after the submit.
    recorded: Option<(usize, FrameTick)>,
    y_row: u32,
    uv_row: u32,
    pool_tx: Sender<Vec<u8>>,
    pool_rx: Receiver<Vec<u8>>,
}

fn align(v: u32) -> u32 {
    v.div_ceil(wgpu::COPY_BYTES_PER_ROW_ALIGNMENT) * wgpu::COPY_BYTES_PER_ROW_ALIGNMENT
}

impl ReadbackRing {
    pub const SLOTS: usize = 4;

    /// Frames of `size` from a `source`-sized canvas. `None` for odd sizes (NV12 needs even
    /// dimensions).
    pub fn new(
        gpu: &GpuContext,
        converter: &OutputConverter,
        source: (u32, u32),
        (width, height): (u32, u32),
    ) -> Option<Self> {
        if !width.is_multiple_of(2) || !height.is_multiple_of(2) {
            tracing::warn!(
                width,
                height,
                "canvas size is odd; encoders need even dimensions"
            );
            return None;
        }
        let (y_row, uv_row) = (align(width), align(width));
        let size = (y_row * height + uv_row * (height / 2)) as u64;
        let slots = (0..Self::SLOTS)
            .map(|_| Slot {
                target: Nv12Target::new(gpu, width, height),
                buffer: gpu.device.create_buffer(&wgpu::BufferDescriptor {
                    label: Some("nv12 readback"),
                    size,
                    usage: wgpu::BufferUsages::MAP_READ | wgpu::BufferUsages::COPY_DST,
                    mapped_at_creation: false,
                }),
                state: Arc::new(AtomicU8::new(IDLE)),
            })
            .collect();
        let (pool_tx, pool_rx) = crossbeam_channel::bounded(Self::SLOTS * 4);
        Some(Self {
            width,
            height,
            source,
            scale: Scale::new(gpu, converter, source, (width, height)),
            slots,
            pending: VecDeque::with_capacity(Self::SLOTS),
            recorded: None,
            y_row,
            uv_row,
            pool_tx,
            pool_rx,
        })
    }

    /// Records NV12 conversion + readback of `input` (the canvas frame of `tick`) into a free
    /// slot. Returns `false` (frame dropped) if every slot is still busy.
    pub fn record(
        &mut self,
        converter: &OutputConverter,
        from: ConvertFrom<'_, '_>,
        encoder: &mut wgpu::CommandEncoder,
        tick: FrameTick,
    ) -> bool {
        let Some(index) = self
            .slots
            .iter()
            .position(|s| s.state.load(Ordering::Acquire) == IDLE)
        else {
            return false;
        };
        let slot = &self.slots[index];
        self.scale
            .convert(converter, encoder, from.input, &slot.target, from.preview);
        copy_plane(
            encoder,
            &slot.target.y,
            &slot.buffer,
            0,
            self.y_row,
            self.height,
        );
        copy_plane(
            encoder,
            &slot.target.uv,
            &slot.buffer,
            (self.y_row * self.height) as u64,
            self.uv_row,
            self.height / 2,
        );
        slot.state.store(IN_FLIGHT, Ordering::Release);
        self.recorded = Some((index, tick));
        true
    }

    /// Requests the mapping of this tick's frame after its commands were submitted.
    pub fn request_map(&mut self) {
        let Some((index, tick)) = self.recorded.take() else {
            return;
        };
        let state = self.slots[index].state.clone();
        self.slots[index]
            .buffer
            .map_async(wgpu::MapMode::Read, .., move |result| {
                state.store(
                    if result.is_ok() { MAPPED } else { FAILED },
                    Ordering::Release,
                );
            });
        self.pending.push_back((index, tick));
    }

    /// Hands every mapped frame (in order) to the canvas's CPU consumers.
    pub fn deliver(
        &mut self,
        consumers: &[VideoConsumer],
        canvas: CanvasId,
        export: Option<&dyn GpuExport>,
        dropped: &AtomicU64,
    ) {
        let size = (self.width, self.height);
        let source = self.source;
        while let Some(&(index, tick)) = self.pending.front() {
            let mine = |c: &&VideoConsumer| {
                c.wants(canvas, source, size, false, export) && c.format.takes(tick)
            };
            let slot = &self.slots[index];
            match slot.state.load(Ordering::Acquire) {
                MAPPED => {}
                FAILED => {
                    slot.state.store(IDLE, Ordering::Release);
                    self.pending.pop_front();
                    dropped.fetch_add(1, Ordering::Relaxed);
                    continue;
                }
                _ => return, // not ready yet; keep order
            }
            self.pending.pop_front();
            let (w, h) = (self.width as usize, self.height as usize);
            let mut data = self.pool_rx.try_recv().unwrap_or_default();
            data.clear();
            data.reserve(w * h * 3 / 2);
            if let Ok(view) = slot.buffer.get_mapped_range(..) {
                for row in 0..h {
                    let start = row * self.y_row as usize;
                    data.extend_from_slice(&view[start..start + w]);
                }
                let uv_base = self.y_row as usize * h;
                for row in 0..h / 2 {
                    let start = uv_base + row * self.uv_row as usize;
                    data.extend_from_slice(&view[start..start + w]);
                }
            }
            slot.buffer.unmap();
            slot.state.store(IDLE, Ordering::Release);

            let count = consumers.iter().filter(mine).count();
            for (i, consumer) in consumers.iter().filter(mine).enumerate() {
                let frame_data = if i + 1 == count {
                    std::mem::take(&mut data)
                } else {
                    data.clone()
                };
                let frame = VideoFrame {
                    timestamp: tick.timestamp,
                    width: self.width,
                    height: self.height,
                    data: frame_data,
                    gpu: None,
                    recycle: Some(self.pool_tx.clone()),
                };
                match consumer.tx.try_send(frame) {
                    Ok(()) => {}
                    Err(TrySendError::Full(_)) => {
                        dropped.fetch_add(1, Ordering::Relaxed);
                    }
                    Err(TrySendError::Disconnected(_)) => {}
                }
            }
        }
    }
}

/// Per-canvas ring of NV12 planes that stay on the GPU, for consumers that take
/// [`GpuFrame`]s. A slot is reused only once every frame holding its handle was dropped;
/// before rendering into it again the queue waits (GPU side) for the consumer's last read.
pub(crate) struct GpuRing {
    pub width: u32,
    pub height: u32,
    pub source: (u32, u32),
    scale: Scale,
    slots: Vec<ExportPlanes>,
    /// Slots rendered this frame, waiting for the post-submit fence value.
    pending: Option<(usize, FrameTick)>,
}

impl GpuRing {
    /// Enough to cover a hardware encoder opening on the first frame (NVENC takes about
    /// 50 ms, three frames at 60 fps); with four, those frames were dropped at every start.
    pub const SLOTS: usize = 8;

    /// Frames of `size` from a `source`-sized canvas. `None` for odd sizes or when the
    /// export can't create planes.
    pub fn new(
        gpu: &GpuContext,
        export: &dyn GpuExport,
        converter: &OutputConverter,
        source: (u32, u32),
        (width, height): (u32, u32),
    ) -> Option<Self> {
        if !width.is_multiple_of(2) || !height.is_multiple_of(2) {
            return None;
        }
        let slots = (0..Self::SLOTS)
            .map(|_| export.create_planes(gpu, width, height))
            .collect::<Option<Vec<_>>>()?;
        Some(Self {
            width,
            height,
            source,
            scale: Scale::new(gpu, converter, source, (width, height)),
            slots,
            pending: None,
        })
    }

    /// Records NV12 conversion of `input` into a free slot. Returns `false` (frame dropped)
    /// if every slot is still held by consumers.
    pub fn record(
        &mut self,
        gpu: &GpuContext,
        export: &dyn GpuExport,
        converter: &OutputConverter,
        from: ConvertFrom<'_, '_>,
        encoder: &mut wgpu::CommandEncoder,
        tick: FrameTick,
    ) -> bool {
        let Some(index) = self
            .slots
            .iter()
            .position(|s| Arc::strong_count(&s.handle) == 1)
        else {
            return false;
        };
        let slot = &self.slots[index];
        export.wait_released(gpu, &slot.handle);
        self.scale
            .convert(converter, encoder, from.input, &slot.target, from.preview);
        self.pending = Some((index, tick));
        true
    }

    /// After submit: hands the frame recorded this tick to the canvas's GPU consumers.
    pub fn deliver(
        &mut self,
        consumers: &[VideoConsumer],
        canvas: CanvasId,
        export: &dyn GpuExport,
        ready: u64,
        dropped: &AtomicU64,
    ) {
        let Some((index, tick)) = self.pending.take() else {
            return;
        };
        let handle = &self.slots[index].handle;
        let size = (self.width, self.height);
        for consumer in consumers.iter().filter(|c| {
            c.wants(canvas, self.source, size, true, Some(export)) && c.format.takes(tick)
        }) {
            let frame = VideoFrame::from_gpu(
                tick.timestamp,
                self.width,
                self.height,
                GpuFrame {
                    planes: handle.clone(),
                    ready,
                },
            );
            match consumer.tx.try_send(frame) {
                Ok(()) => {}
                Err(TrySendError::Full(_)) => {
                    dropped.fetch_add(1, Ordering::Relaxed);
                }
                Err(TrySendError::Disconnected(_)) => {}
            }
        }
    }

    pub fn has_pending(&self) -> bool {
        self.pending.is_some()
    }
}

/// Converts at the canvas size, or scaled when the ring's frames are smaller.
struct Scale(Option<ConvertScale>);

/// What a ring's conversion reads: the canvas, and the preview still to be drawn this frame
/// (a full-size conversion draws it in the same pass and takes it).
pub(crate) struct ConvertFrom<'a, 'p> {
    pub input: &'a ConvertInput,
    pub preview: &'p mut Option<&'a wgpu::TextureView>,
}

impl Scale {
    fn new(
        gpu: &GpuContext,
        converter: &OutputConverter,
        source: (u32, u32),
        size: (u32, u32),
    ) -> Self {
        Self((source != size).then(|| converter.create_scale(gpu, source, size)))
    }

    /// Converts into `target`. A full-size conversion also draws `preview` (taking it) in the
    /// same pass, reading the canvas once for both.
    fn convert(
        &self,
        converter: &OutputConverter,
        encoder: &mut wgpu::CommandEncoder,
        input: &ConvertInput,
        target: &Nv12Target,
        preview: &mut Option<&wgpu::TextureView>,
    ) {
        match (&self.0, preview.take()) {
            (Some(scale), p) => {
                *preview = p;
                converter.to_nv12_scaled(encoder, input, scale, target);
            }
            (None, Some(p)) => converter.to_nv12_and_srgb(encoder, input, target, p),
            (None, None) => converter.to_nv12(encoder, input, target),
        }
    }
}

fn copy_plane(
    encoder: &mut wgpu::CommandEncoder,
    texture: &wgpu::Texture,
    buffer: &wgpu::Buffer,
    offset: u64,
    bytes_per_row: u32,
    rows: u32,
) {
    encoder.copy_texture_to_buffer(
        texture.as_image_copy(),
        wgpu::TexelCopyBufferInfo {
            buffer,
            layout: wgpu::TexelCopyBufferLayout {
                offset,
                bytes_per_row: Some(bytes_per_row),
                rows_per_image: Some(rows),
            },
        },
        texture.size(),
    );
}

#[cfg(test)]
mod tests {
    use super::{FrameFormat, FrameTick};
    use estream_core::Timestamp;

    fn fit(short_side: u32, w: u32, h: u32) -> (u32, u32) {
        FrameFormat {
            short_side: Some(short_side),
            step: 1,
        }
        .size(w, h)
    }

    #[test]
    fn sizes_keep_the_aspect_and_stay_even() {
        assert_eq!(fit(720, 1920, 1080), (1280, 720));
        assert_eq!(fit(480, 1920, 1080), (854, 480));
        assert_eq!(fit(720, 2560, 1440), (1280, 720));
        // Portrait canvases fit the short side too.
        assert_eq!(fit(720, 1080, 1920), (720, 1280));
        assert_eq!(fit(720, 2560, 1080), (1706, 720));
    }

    #[test]
    fn never_upscales() {
        assert_eq!(fit(720, 1280, 720), (1280, 720));
        assert_eq!(fit(720, 854, 480), (854, 480));
        assert_eq!(FrameFormat::default().size(1920, 1080), (1920, 1080));
    }

    /// The ticks of `rendered` clock indices (skipped counts filled in) that `format` takes.
    fn taken(format: FrameFormat, rendered: &[u64]) -> Vec<u64> {
        let mut previous: Option<u64> = None;
        rendered
            .iter()
            .filter(|&&index| {
                let skipped = previous.map_or(index, |p| index - p - 1);
                previous = Some(index);
                format.takes(FrameTick {
                    index,
                    timestamp: Timestamp(0),
                    skipped,
                })
            })
            .copied()
            .collect()
    }

    const HALF: FrameFormat = FrameFormat {
        short_side: None,
        step: 2,
    };

    #[test]
    fn half_rate_takes_every_other_frame() {
        assert_eq!(taken(HALF, &[0, 1, 2, 3, 4, 5]), [0, 2, 4]);
        assert_eq!(taken(FrameFormat::default(), &[0, 1, 2, 3]), [0, 1, 2, 3]);
    }

    #[test]
    fn half_rate_keeps_a_canvas_that_falls_behind() {
        // A canvas managing every other tick, on odd ones: every frame is needed.
        assert_eq!(taken(HALF, &[1, 3, 5, 7]), [1, 3, 5, 7]);
        // Uneven lag: one frame per two-tick run, the first rendered in it.
        assert_eq!(taken(HALF, &[0, 1, 3, 4, 5, 8, 9]), [0, 3, 4, 8]);
        // Slower than half the rate: every frame.
        assert_eq!(taken(HALF, &[2, 5, 9, 12]), [2, 5, 9, 12]);
        // A first frame late after start.
        assert_eq!(taken(HALF, &[3, 4, 5]), [3, 4]);
    }
}
