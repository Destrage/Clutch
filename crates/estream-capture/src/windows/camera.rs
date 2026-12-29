//! Video capture devices (webcams, capture cards) via Media Foundation.
//!
//! A worker thread reads frames with an `IMFSourceReader` (which decodes MJPEG /
//! converts YUY2 to NV12 for us); the video thread uploads the NV12 planes and
//! converts them to RGB on the GPU with the stream's color matrix and range.

pub use crate::camera::{CameraFormat, best_format};
use crate::cover::{Cover, CoverSettings, Picture};
use crate::power::{self, KeepOff, OpenCamera};
use estream_core::{Size, Timestamp};
use estream_engine::source::parse;
use estream_engine::{
    Property, PropertySchema, SelectOption, SourceContext, SourceError, SourceFrame, SourceStatus,
    SourceType, VideoSource,
};
use estream_gpu::{Nv12Frame, YuvConverter, YuvMatrix, wgpu};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::{Arc, LazyLock, Mutex, OnceLock};
use std::time::{Duration, Instant};
use windows::Win32::Media::MediaFoundation::*;
use windows::Win32::System::Com::{COINIT_MULTITHREADED, CoInitializeEx, CoTaskMemFree};
use windows::core::{GUID, Interface, PWSTR};

fn startup() -> bool {
    static STARTED: OnceLock<bool> = OnceLock::new();
    *STARTED.get_or_init(|| {
        // SAFETY: global MF initialization, done once per process.
        unsafe { MFStartup(MF_VERSION, MFSTARTUP_FULL).is_ok() }
    })
}

#[derive(Clone, Debug, PartialEq)]
pub struct CameraDevice {
    /// Symbolic link (stable id).
    pub id: String,
    pub name: String,
}

fn subtype_name(g: GUID) -> String {
    match g {
        x if x == MFVideoFormat_NV12 => "NV12".into(),
        x if x == MFVideoFormat_MJPG => "MJPG".into(),
        x if x == MFVideoFormat_YUY2 => "YUY2".into(),
        x if x == MFVideoFormat_RGB32 => "RGB32".into(),
        x if x == MFVideoFormat_H264 => "H264".into(),
        x if x == MFVideoFormat_I420 => "I420".into(),
        other => {
            // FourCC types store the code in the first 4 bytes.
            let b = other.data1.to_le_bytes();
            if b.iter().all(|c| c.is_ascii_alphanumeric()) {
                String::from_utf8_lossy(&b).into_owned()
            } else {
                format!("{other:?}")
            }
        }
    }
}

/// Lists connected video capture devices.
pub fn devices() -> Vec<CameraDevice> {
    if !startup() {
        return Vec::new();
    }
    // SAFETY: COM calls with checked results; the activate array and strings
    // are freed with CoTaskMemFree.
    unsafe {
        let mut attrs = None;
        if MFCreateAttributes(&mut attrs, 1).is_err() {
            return Vec::new();
        }
        let Some(attrs) = attrs else {
            return Vec::new();
        };
        if attrs
            .SetGUID(
                &MF_DEVSOURCE_ATTRIBUTE_SOURCE_TYPE,
                &MF_DEVSOURCE_ATTRIBUTE_SOURCE_TYPE_VIDCAP_GUID,
            )
            .is_err()
        {
            return Vec::new();
        }
        let mut list: *mut Option<IMFActivate> = std::ptr::null_mut();
        let mut count = 0u32;
        if MFEnumDeviceSources(&attrs, &mut list, &mut count).is_err() || list.is_null() {
            return Vec::new();
        }
        let mut out = Vec::new();
        for i in 0..count as usize {
            let Some(activate) = (*list.add(i)).take() else {
                continue;
            };
            let name = get_string(&activate, &MF_DEVSOURCE_ATTRIBUTE_FRIENDLY_NAME);
            let id = get_string(
                &activate,
                &MF_DEVSOURCE_ATTRIBUTE_SOURCE_TYPE_VIDCAP_SYMBOLIC_LINK,
            );
            if let (Some(name), Some(id)) = (name, id) {
                out.push(CameraDevice { id, name });
            }
        }
        CoTaskMemFree(Some(list as *const _));
        out
    }
}

unsafe fn get_string(attrs: &IMFActivate, key: &GUID) -> Option<String> {
    let mut value = PWSTR::null();
    let mut len = 0u32;
    // SAFETY: MF allocates the string; we free it after copying.
    unsafe {
        attrs.GetAllocatedString(key, &mut value, &mut len).ok()?;
        let s = value.to_string().ok();
        CoTaskMemFree(Some(value.0 as *const _));
        s
    }
}

fn open_reader(id: &str) -> windows::core::Result<IMFSourceReader> {
    // SAFETY: COM calls with checked results.
    unsafe {
        let mut attrs = None;
        MFCreateAttributes(&mut attrs, 2)?;
        let attrs = attrs.ok_or_else(windows::core::Error::empty)?;
        attrs.SetGUID(
            &MF_DEVSOURCE_ATTRIBUTE_SOURCE_TYPE,
            &MF_DEVSOURCE_ATTRIBUTE_SOURCE_TYPE_VIDCAP_GUID,
        )?;
        let wide: Vec<u16> = id.encode_utf16().chain(Some(0)).collect();
        attrs.SetString(
            &MF_DEVSOURCE_ATTRIBUTE_SOURCE_TYPE_VIDCAP_SYMBOLIC_LINK,
            windows::core::PCWSTR(wide.as_ptr()),
        )?;
        let source = MFCreateDeviceSource(&attrs)?;

        let mut reader_attrs = None;
        MFCreateAttributes(&mut reader_attrs, 1)?;
        let reader_attrs = reader_attrs.ok_or_else(windows::core::Error::empty)?;
        // Lets the reader decode MJPEG and convert YUY2 etc. to NV12.
        reader_attrs.SetUINT32(&MF_SOURCE_READER_ENABLE_ADVANCED_VIDEO_PROCESSING, 1)?;
        MFCreateSourceReaderFromMediaSource(&source, &reader_attrs)
    }
}

const STREAM: u32 = MF_SOURCE_READER_FIRST_VIDEO_STREAM.0 as u32;

fn unpack(v: u64) -> (u32, u32) {
    ((v >> 32) as u32, v as u32)
}

fn native_formats(reader: &IMFSourceReader) -> Vec<(u32, CameraFormat)> {
    let mut out = Vec::new();
    for index in 0.. {
        // SAFETY: COM queries with checked results.
        let Ok(t) = (unsafe { reader.GetNativeMediaType(STREAM, index) }) else {
            break;
        };
        // SAFETY: attribute reads on a valid media type.
        let parsed = unsafe {
            (|| -> windows::core::Result<CameraFormat> {
                let (width, height) = unpack(t.GetUINT64(&MF_MT_FRAME_SIZE)?);
                let (fps_num, fps_den) = unpack(t.GetUINT64(&MF_MT_FRAME_RATE)?);
                Ok(CameraFormat {
                    width,
                    height,
                    fps_num,
                    fps_den,
                    subtype: subtype_name(t.GetGUID(&MF_MT_SUBTYPE)?),
                })
            })()
        };
        if let Ok(f) = parsed {
            out.push((index, f));
        }
    }
    out
}

static FORMATS: LazyLock<Mutex<HashMap<String, Vec<CameraFormat>>>> = LazyLock::new(Mutex::default);

fn found_formats(id: &str) -> Option<Vec<CameraFormat>> {
    FORMATS.lock().ok().and_then(|c| c.get(id).cloned())
}

/// Formats a device supports (cached; opening a device is slow).
pub fn formats(id: &str) -> Vec<CameraFormat> {
    if let Some(found) = found_formats(id) {
        return found;
    }
    if !startup() {
        return Vec::new();
    }
    let mut list: Vec<CameraFormat> = open_reader(id)
        .map(|r| native_formats(&r).into_iter().map(|(_, f)| f).collect())
        .unwrap_or_default();
    // Compressed bitstreams (H.264) need a decoder path we don't use here.
    list.retain(|f| f.subtype != "H264");
    list.sort_by(|a, b| {
        (b.width * b.height, (b.fps() * 1000.0) as u64)
            .cmp(&(a.width * a.height, (a.fps() * 1000.0) as u64))
    });
    list.dedup_by(|a, b| a.key() == b.key());
    if let Ok(mut c) = FORMATS.lock() {
        c.insert(id.to_owned(), list.clone());
    }
    list
}

// ------------------------------------------------------------------ worker

#[derive(Default)]
struct Shared {
    frame: Vec<u8>,
    width: u32,
    height: u32,
    stride: u32,
    matrix: Option<YuvMatrix>,
    full_range: bool,
    sequence: u64,
    /// Set when the worker stops (with a reason).
    stopped: Option<Stopped>,
}

/// Why a camera worker stopped.
#[derive(Clone, Debug)]
struct Stopped {
    reason: String,
    /// The camera is still connected: reading just failed (a USB hiccup, a glitched frame), so
    /// opening it again right away usually works.
    still_connected: bool,
    /// Another app took the camera (Windows 10 lets one app use a camera at a time). Opening it
    /// again at once would only take it back and start a tug of war.
    taken: bool,
}

/// What a camera says when another app opens it (`MF_E_VIDEO_RECORDING_DEVICE_PREEMPTED`).
const PREEMPTED: windows::core::HRESULT = windows::core::HRESULT(0xC00D3EA3_u32 as i32);
const TAKEN: &str =
    "Another app is using this camera. Close the camera there and Clutch picks it up again.";

/// One reader per camera, shared by every source that shows it. Windows 10 gives a camera to one
/// reader at a time, so two sources each opening the same webcam would keep taking it from each
/// other. A second source joins the running reader (and its format).
fn shared_worker(device: &str, format: &str) -> Arc<Worker> {
    static WORKERS: OnceLock<Mutex<HashMap<String, std::sync::Weak<Worker>>>> = OnceLock::new();
    let mut workers = WORKERS
        .get_or_init(Default::default)
        .lock()
        .unwrap_or_else(|e| e.into_inner());
    workers.retain(|_, w| w.strong_count() > 0);
    if let Some(running) = workers.get(device).and_then(std::sync::Weak::upgrade)
        && running.shared.lock().is_ok_and(|s| s.stopped.is_none())
    {
        return running;
    }
    let worker = Arc::new(spawn_worker(device.to_owned(), format.to_owned()));
    workers.insert(device.to_owned(), Arc::downgrade(&worker));
    worker
}

struct Worker {
    stop: Arc<AtomicBool>,
    shared: Arc<Mutex<Shared>>,
    /// Frames a second the camera was set to (`f32` bits; 0 before that).
    rate: Arc<AtomicU32>,
}

impl Drop for Worker {
    fn drop(&mut self) {
        // The thread notices after the read it is in and closes the camera. Waiting for that
        // (a stalled read takes long) would stop the video thread.
        self.stop.store(true, Ordering::Release);
    }
}

fn spawn_worker(device: String, format: String) -> Worker {
    let stop = Arc::new(AtomicBool::new(false));
    let shared = Arc::new(Mutex::new(Shared::default()));
    let rate = Arc::new(AtomicU32::new(0));
    {
        let (stop, shared, rate) = (stop.clone(), shared.clone(), rate.clone());
        let spawned = std::thread::Builder::new()
            .name("estream-camera".into())
            .spawn(move || {
                let reason = match run_worker(&device, &format, &stop, &shared, &rate) {
                    Ok(()) => "Camera stopped".to_owned(),
                    Err(e) => e,
                };
                if stop.load(Ordering::Acquire) {
                    return;
                }
                let still_connected = devices().iter().any(|d| d.id == device);
                let taken = reason == TAKEN;
                if let Ok(mut s) = shared.lock() {
                    s.stopped = Some(Stopped {
                        reason: if still_connected {
                            reason
                        } else {
                            "Camera disconnected".into()
                        },
                        still_connected,
                        taken,
                    });
                }
            });
        if let Err(e) = spawned {
            tracing::error!(error = %e, "couldn't start a camera thread");
        }
    }
    Worker { stop, shared, rate }
}

fn run_worker(
    device: &str,
    format: &str,
    stop: &AtomicBool,
    shared: &Mutex<Shared>,
    rate: &AtomicU32,
) -> Result<(), String> {
    let Some(mut open) = OpenCamera::wait(device, stop) else {
        return Ok(());
    };
    // SAFETY: per-thread COM init; balanced by thread exit.
    let _ = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) };
    if !startup() {
        return Err("Media Foundation is unavailable".into());
    }
    if !devices().iter().any(|d| d.id == device) {
        return Err("Camera is not connected".into());
    }
    let reader =
        open_reader(device).map_err(|e| format!("Couldn't open the camera: {}", e.message()))?;
    let natives = native_formats(&reader);
    let wanted = natives
        .iter()
        .find(|(_, f)| f.key() == format)
        .or_else(|| {
            let best = best_format(&natives.iter().map(|(_, f)| f.clone()).collect::<Vec<_>>())?;
            natives.iter().find(|(_, f)| *f == best)
        })
        .cloned()
        .ok_or("The camera reports no usable formats")?;
    rate.store((wanted.1.fps() as f32).to_bits(), Ordering::Release);

    // SAFETY: COM calls with checked results.
    let (width, height, matrix, full_range) = unsafe {
        let native = reader
            .GetNativeMediaType(STREAM, wanted.0)
            .map_err(|e| e.message())?;
        reader
            .SetCurrentMediaType(STREAM, None, &native)
            .map_err(|e| e.message())?;
        let out = MFCreateMediaType().map_err(|e| e.message())?;
        out.SetGUID(&MF_MT_MAJOR_TYPE, &MFMediaType_Video)
            .map_err(|e| e.message())?;
        out.SetGUID(&MF_MT_SUBTYPE, &MFVideoFormat_NV12)
            .map_err(|e| e.message())?;
        out.SetUINT64(
            &MF_MT_FRAME_SIZE,
            ((wanted.1.width as u64) << 32) | wanted.1.height as u64,
        )
        .map_err(|e| e.message())?;
        reader
            .SetCurrentMediaType(STREAM, None, &out)
            .map_err(|e| format!("The camera can't deliver this format: {}", e.message()))?;
        let current = reader
            .GetCurrentMediaType(STREAM)
            .map_err(|e| e.message())?;
        let (w, h) = unpack(
            current
                .GetUINT64(&MF_MT_FRAME_SIZE)
                .map_err(|e| e.message())?,
        );
        let matrix = match current
            .GetUINT32(&MF_MT_YUV_MATRIX)
            .map(|m| MFVideoTransferMatrix(m as i32))
        {
            Ok(m) if m == MFVideoTransferMatrix_BT601 => Some(YuvMatrix::Bt601),
            Ok(m) if m == MFVideoTransferMatrix_BT709 => Some(YuvMatrix::Bt709),
            _ => None,
        };
        let full = current
            .GetUINT32(&MF_MT_VIDEO_NOMINAL_RANGE)
            .is_ok_and(|r| MFNominalRange(r as i32) == MFNominalRange_0_255);
        (w, h, matrix, full)
    };
    open.started = true;
    tracing::info!(device, format = %wanted.1.label(), "camera started");

    let mut back: Vec<u8> = Vec::new();
    while !stop.load(Ordering::Acquire) {
        let mut flags = 0u32;
        let mut sample: Option<IMFSample> = None;
        let asked = Instant::now();
        // SAFETY: synchronous read with valid out-pointers.
        let read = unsafe {
            reader.ReadSample(STREAM, 0, None, Some(&mut flags), None, Some(&mut sample))
        };
        // A read that took this long is a stall (frames normally come every 33 ms or so).
        let waited = asked.elapsed();
        if waited > Duration::from_millis(500) {
            tracing::warn!(
                device,
                waited_ms = waited.as_millis() as u64,
                ok = read.is_ok(),
                "camera read stalled"
            );
        }
        // Once a read fails the reader doesn't recover; the source opens the camera again.
        if read.is_err()
            || flags & MF_SOURCE_READERF_ERROR.0 as u32 != 0
            || flags & MF_SOURCE_READERF_ENDOFSTREAM.0 as u32 != 0
        {
            let code = read.err().map(|e| e.code());
            tracing::warn!(device, error = ?code, flags, "camera read failed");
            if code == Some(PREEMPTED) {
                return Err(TAKEN.into());
            }
            return Err("The camera stopped sending pictures".into());
        }
        let Some(sample) = sample else { continue };
        // SAFETY: the buffer is locked only for the copy below.
        let stride = unsafe {
            let Ok(buffer) = sample.ConvertToContiguousBuffer() else {
                continue;
            };
            let mut stride = width;
            let mut ptr: *mut u8 = std::ptr::null_mut();
            let two_d = buffer.cast::<IMF2DBuffer>().ok();
            let locked = match &two_d {
                Some(b) => {
                    let mut pitch = 0i32;
                    let r = b.Lock2D(&mut ptr, &mut pitch);
                    if pitch > 0 {
                        stride = pitch as u32;
                    }
                    r
                }
                None => buffer.Lock(&mut ptr, None, None),
            };
            if locked.is_err() || ptr.is_null() {
                continue;
            }
            let len = (stride * height + stride * (height / 2)) as usize;
            back.clear();
            back.extend_from_slice(std::slice::from_raw_parts(ptr, len));
            match &two_d {
                Some(b) => {
                    let _ = b.Unlock2D();
                }
                None => {
                    let _ = buffer.Unlock();
                }
            }
            stride
        };
        if let Ok(mut s) = shared.lock() {
            std::mem::swap(&mut s.frame, &mut back);
            s.width = width;
            s.height = height;
            s.stride = stride;
            s.matrix = matrix;
            s.full_range = full_range;
            s.sequence += 1;
        }
    }
    Ok(())
}

// ------------------------------------------------------------------ source

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct CameraSettings {
    pub device: String,
    /// Format key (see [`CameraFormat::key`]); empty = automatic.
    pub format: String,
    /// Turned off: the camera isn't opened.
    #[serde(rename = "camera_off")]
    pub off: bool,
    #[serde(flatten)]
    pub(crate) cover: CoverSettings,
}

pub struct CameraSource {
    settings: CameraSettings,
    worker: Option<Arc<Worker>>,
    converter: Arc<YuvConverter>,
    frame: Option<Nv12Frame>,
    binding: Option<wgpu::BindGroup>,
    sequence: u64,
    /// With an avatar on. Camera pictures then only go in here, never into `frame`.
    cover: Option<Cover>,
    status: SourceStatus,
    next_attempt: Instant,
    /// When the camera recently dropped out while still connected (to notice it happening often).
    dropouts: Vec<Instant>,
    /// While the settings turn the camera off.
    keep_off: Option<KeepOff>,
    /// Whether it is off now, through these settings or another source's.
    off: bool,
}

/// Dropouts within this window that make the camera count as unreliable.
const DROPOUT_WINDOW: Duration = Duration::from_secs(20);
const DROPOUTS_SHOWN: usize = 3;

impl CameraSource {
    fn new(ctx: &SourceContext<'_>) -> Self {
        Self {
            settings: CameraSettings::default(),
            worker: None,
            converter: YuvConverter::new(ctx.gpu),
            frame: None,
            binding: None,
            sequence: 0,
            cover: None,
            status: SourceStatus::Unavailable("Starting camera…".into()),
            next_attempt: Instant::now(),
            dropouts: Vec::new(),
            keep_off: None,
            off: false,
        }
    }

    /// Turns the camera off or on. Off lets go of it and of everything it showed.
    fn set_off(&mut self, ctx: &SourceContext<'_>, off: bool) {
        self.off = off;
        self.worker = None;
        self.frame = None;
        self.binding = None;
        self.cover = None;
        self.sequence = 0;
        self.dropouts.clear();
        self.next_attempt = Instant::now();
        if off {
            self.status = SourceStatus::Off;
        } else {
            self.status = SourceStatus::Unavailable("Starting camera…".into());
            let none = CoverSettings::default();
            Cover::apply(&mut self.cover, ctx, &none, &self.settings.cover);
        }
    }

    /// Takes the newest picture from the camera, if there is one.
    fn read(&mut self, ctx: &SourceContext<'_>, encoder: &mut wgpu::CommandEncoder) {
        if self.settings.device.is_empty() {
            self.status = SourceStatus::Unavailable("Choose a camera".into());
            return;
        }
        if self.worker.is_none() && Instant::now() >= self.next_attempt {
            self.worker = Some(shared_worker(&self.settings.device, &self.settings.format));
        }
        let Some(worker) = &self.worker else { return };
        // Never block the video thread: skip this tick if the worker holds the lock.
        let Ok(shared) = worker.shared.try_lock() else {
            return;
        };
        // Left in place (not taken): every source sharing this reader needs to see it.
        if let Some(stopped) = shared.stopped.clone() {
            drop(shared);
            self.worker = None;
            let now = Instant::now();
            if stopped.taken {
                // Wait for the other app to let go instead of grabbing the camera back.
                self.next_attempt = now + Duration::from_secs(3);
                self.status = SourceStatus::Unavailable(stopped.reason);
            } else if stopped.still_connected && self.frame().is_some() {
                // A hiccup while running: open it again at once and keep showing the last
                // picture meanwhile. Only say something when it keeps happening.
                self.dropouts
                    .retain(|t| now.duration_since(*t) < DROPOUT_WINDOW);
                self.dropouts.push(now);
                self.next_attempt = now;
                if self.dropouts.len() >= DROPOUTS_SHOWN {
                    self.status = SourceStatus::Unavailable(
                        "The camera keeps dropping out. Try another USB port (not a hub) or a \
                         lower resolution."
                            .into(),
                    );
                }
            } else {
                self.next_attempt = now + Duration::from_secs(2);
                self.status = SourceStatus::Unavailable(stopped.reason);
            }
            return;
        }
        if shared.sequence == self.sequence || shared.frame.is_empty() {
            return;
        }
        self.sequence = shared.sequence;
        let (w, h) = (shared.width, shared.height);
        let matrix = shared.matrix.unwrap_or(YuvMatrix::for_height(h));
        if let Some(cover) = &mut self.cover {
            cover.submit(
                Picture {
                    data: &shared.frame,
                    width: w,
                    height: h,
                    stride: shared.stride,
                    matrix,
                    full_range: shared.full_range,
                },
                Instant::now(),
            );
            drop(shared);
            self.running();
            return;
        }
        if self
            .frame
            .as_ref()
            .is_none_or(|f| f.width != (w & !1) || f.height != (h & !1))
        {
            let frame = self.converter.create_frame(ctx.gpu, w, h);
            self.binding = Some(
                ctx.compositor
                    .create_source_binding(ctx.gpu, &frame.output.create_view(&Default::default())),
            );
            self.frame = Some(frame);
        }
        if let Some(frame) = &self.frame {
            frame.upload(
                ctx.gpu,
                &shared.frame,
                shared.stride,
                matrix,
                shared.full_range,
            );
            drop(shared);
            frame.convert(&self.converter, encoder);
            self.running();
        }
    }

    /// A picture arrived.
    fn running(&mut self) {
        // A warning about repeated dropouts stays up until they stop for a while.
        let now = Instant::now();
        self.dropouts
            .retain(|t| now.duration_since(*t) < DROPOUT_WINDOW);
        if self.dropouts.len() < DROPOUTS_SHOWN {
            self.status = SourceStatus::Active;
        }
    }
}

impl VideoSource for CameraSource {
    fn update(&mut self, ctx: &SourceContext<'_>, settings: &Value) -> Result<(), SourceError> {
        let new: CameraSettings = parse(settings)?;
        self.keep_off = KeepOff::wanted(new.off, &new.device);
        let off = new.off || power::kept_off(&new.device);
        if off || self.off {
            self.settings = new;
            self.set_off(ctx, off);
            return Ok(());
        }
        if (&new.device, &new.format) != (&self.settings.device, &self.settings.format) {
            self.worker = None;
            self.next_attempt = Instant::now();
        }
        if new.cover.mode().is_some() {
            // The uncovered picture goes at once, not when the covered one is ready.
            self.frame = None;
            self.binding = None;
        }
        Cover::apply(&mut self.cover, ctx, &self.settings.cover, &new.cover);
        self.settings = new;
        Ok(())
    }

    fn tick(&mut self, ctx: &SourceContext<'_>, encoder: &mut wgpu::CommandEncoder, _: Timestamp) {
        // Another source can turn the same camera off or on.
        let off = self.settings.off || power::kept_off(&self.settings.device);
        if off != self.off {
            self.set_off(ctx, off);
        }
        if off {
            return;
        }
        self.read(ctx, encoder);
        if let Some(cover) = &mut self.cover {
            cover.tick(ctx, encoder, Instant::now());
        }
    }

    fn frame(&self) -> Option<SourceFrame<'_>> {
        if let Some(cover) = &self.cover {
            return cover.frame();
        }
        let frame = self.frame.as_ref()?;
        Some(SourceFrame {
            binding: self.binding.as_ref()?,
            size: Size::new(frame.width as f32, frame.height as f32),
        })
    }

    fn status(&self) -> SourceStatus {
        if let Some(cover) = &self.cover {
            return cover.status(&self.status);
        }
        self.status.clone()
    }

    fn frame_rate(&self) -> Option<f64> {
        let rate = self.worker.as_ref()?.rate.load(Ordering::Acquire);
        Some(f64::from(f32::from_bits(rate))).filter(|r| *r > 0.0)
    }
}

pub fn source_type() -> SourceType {
    SourceType::new(
        "camera",
        "Video capture device",
        "Webcams and capture cards",
        |settings| {
            let devices = devices();
            let mut device_options: Vec<SelectOption> = devices
                .iter()
                .map(|d| SelectOption::new(d.id.clone(), d.name.clone()))
                .collect();
            let current = settings
                .get("device")
                .and_then(Value::as_str)
                .unwrap_or_default()
                .to_owned();
            if !current.is_empty() && !devices.iter().any(|d| d.id == current) {
                device_options.insert(0, SelectOption::new(current.clone(), "Disconnected camera"));
            }
            let device = if current.is_empty() {
                devices.first().map(|d| d.id.clone()).unwrap_or_default()
            } else {
                current
            };
            let mut list = vec![Property::select(
                "device",
                "Device",
                device_options,
                device.clone(),
            )];
            list.extend(power::properties(
                settings,
                &device,
                |d| found_formats(d).unwrap_or_default(),
                formats,
            ));
            list.extend(
                parse::<CoverSettings>(settings)
                    .unwrap_or_default()
                    .properties(false),
            );
            PropertySchema::new(list)
        },
        |ctx, settings| {
            let mut s = CameraSource::new(ctx);
            s.update(ctx, settings)?;
            Ok(Box::new(s))
        },
    )
    .with_validation(|_| {
        let mut list = vec![
            Property::select("device", "Device", vec![], ""),
            Property::select("format", "Resolution / frame rate", vec![], ""),
            power::validation(),
        ];
        list.extend(CoverSettings::default().properties(true));
        PropertySchema::new(list)
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    #[allow(clippy::unwrap_used, clippy::expect_used)]
    fn turning_the_avatar_on_drops_the_uncovered_picture_at_once() {
        use estream_gpu::{Compositor, GpuContext, GpuOptions, GradientRenderer};
        let software = GpuOptions {
            force_software: true,
            ..Default::default()
        };
        let gpu = GpuContext::new_headless(&GpuOptions::default())
            .or_else(|_| GpuContext::new_headless(&software))
            .unwrap();
        let ctx = SourceContext {
            gpu: &gpu,
            compositor: &Compositor::new(&gpu),
            gradients: &GradientRenderer::new(&gpu),
            source: estream_core::SourceId::new(),
        };
        let mut source = CameraSource::new(&ctx);
        let frame = source.converter.create_frame(&gpu, 64, 48);
        let view = frame.output.create_view(&Default::default());
        source.binding = Some(ctx.compositor.create_source_binding(&gpu, &view));
        source.frame = Some(frame);
        assert!(source.frame().is_some());
        for avatar in ["mask", "avatar"] {
            source
                .update(&ctx, &serde_json::json!({ "avatar": avatar }))
                .unwrap();
            assert!(source.frame().is_none(), "{avatar}");
            assert!(source.frame.is_none() && source.binding.is_none());
        }
        source
            .update(&ctx, &serde_json::json!({ "avatar": 5 }))
            .expect_err("not a choice");
        assert!(source.cover.is_some(), "bad settings leave the avatar on");
    }

    #[test]
    #[allow(clippy::unwrap_used)]
    fn a_camera_that_is_off_is_closed_and_shows_nothing_in_every_source() {
        use estream_gpu::{Compositor, GpuContext, GpuOptions, GradientRenderer};
        let software = GpuOptions {
            force_software: true,
            ..Default::default()
        };
        let gpu = GpuContext::new_headless(&GpuOptions::default())
            .or_else(|_| GpuContext::new_headless(&software))
            .unwrap();
        let ctx = SourceContext {
            gpu: &gpu,
            compositor: &Compositor::new(&gpu),
            gradients: &GradientRenderer::new(&gpu),
            source: estream_core::SourceId::new(),
        };
        // No such camera: nothing real is turned on.
        let on = serde_json::json!({ "device": "test:no-such-camera", "avatar": "mask" });
        let mut off = on.clone();
        off["camera_off"] = true.into();
        let tick = |s: &mut CameraSource| {
            let mut encoder = gpu.device.create_command_encoder(&Default::default());
            s.tick(&ctx, &mut encoder, Timestamp::ZERO);
        };
        let (mut a, mut b) = (CameraSource::new(&ctx), CameraSource::new(&ctx));
        a.update(&ctx, &on).unwrap();
        b.update(&ctx, &on).unwrap();
        tick(&mut b);
        assert!(b.worker.is_some() && b.cover.is_some());

        a.update(&ctx, &off).unwrap();
        tick(&mut a);
        tick(&mut b);
        for s in [&a, &b] {
            assert_eq!(s.status(), SourceStatus::Off);
            assert!(s.worker.is_none() && s.cover.is_none() && s.frame().is_none());
        }

        a.update(&ctx, &on).unwrap();
        tick(&mut b);
        for s in [&a, &b] {
            assert_ne!(s.status(), SourceStatus::Off);
            assert!(s.cover.is_some(), "the avatar is back before any picture");
        }
        assert!(b.worker.is_some());
    }

    #[test]
    fn enumeration_does_not_crash() {
        for d in devices() {
            assert!(!d.id.is_empty());
        }
    }
}
