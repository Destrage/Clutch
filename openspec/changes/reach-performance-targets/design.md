## Context
After `improve-pipeline-performance`, the recording benchmark (2026-12-04) shows Clutch at
2.51% CPU of 20 cores and 709 MB of private memory, against targets of 0.75% and 500 MB.
The video thread accounts for only about 0.3 ms per frame. This change finds where the rest
goes and removes it.

## Decisions

### GPU load from adapter statistics
- Total GPU load is read from `D3DKMTQueryStatistics` instead of the wildcard counter. The
  query asks for each 3D node's global running time; nodes are typed through
  `KMTQAITYPE_NODEMETADATA`. The figure reported is the busiest 3D engine on the busiest
  adapter. If statistics can't be read when Clutch starts, or a read fails later, Clutch goes
  back to the counter.
- Measured 2026-12-04, debug build, with Apex running (GPU at 60–80%): the two figures agreed
  to within 4 points (mostly exactly). Each sample cost 0.60 ms with the statistics against
  0.89 ms with the counter. The counter was therefore not the large CPU cost the proposal first
  suspected: once a second, it is under 0.1% of a core.

### Where the CPU goes (task 1.2)
Benchmark run 2026-12-04, release build, Apex Legends on the main monitor. Clutch was open
maximized on the second monitor, so the window counted as in the background (visible but
unfocused), which is also how a streamer usually runs it. CPU per thread over 150 s, total
509 ms/s (2.55% of 20 cores):

| Thread | ms/s | Share |
|---|---|---|
| main (UI) | 366 | 72% |
| estream-encoder | 64 | 12.5% |
| Windows.Graphics.Capture callbacks | 18 | 3.6% |
| NVIDIA driver threads | 16 | 3.1% |
| WASAPI + mic capture + mixer | 31 | 6% |
| file writer, video, system stats | 13 | 2.5% |

UI thread, debug build, same window size, off-screen: 40 redraws a second at 16.6 ms of CPU
each, and the tick itself at only 29 ms/s. A sampling profiler (the UI thread suspended
1000 times a second and its stack unwound in-process; no admin rights needed) showed about
half of the UI thread inside `femtovg::renderer::wgpu::CommandToPipelineAndBindGroupMapper::
update_renderpass` → `wgpu::Device::create_render_pipeline` → naga HLSL output and D3D12
shader loading: render pipelines were rebuilt on every frame.

### FemtoVG pipeline cache
femtovg 0.27's wgpu renderer drops every cached pipeline that a flush did not use. Slint
flushes several times per frame (layers to textures, then the window), so each flush evicted
the pipelines of the others. Clutch now patches femtovg (`vendor/femtovg`, through
`[patch.crates-io]`) so that a pipeline is dropped only after 300 flushes without use. The
vendored crate is excluded from the workspace, so workspace lints don't apply to it.
`vendor/femtovg/CLUTCH-PATCH.md` records the change.

Debug build, same scene: CPU per redraw 16.6 → 2.5 ms; UI thread 757 → 254 ms/s; whole process
4.47% → 1.82% of 20 cores. The UI thread now waits 65% of the time.

Renderer alternatives checked first: Slint's Skia renderer was about 17% cheaper per process
than FemtoVG before this fix (see `improve-pipeline-performance` design), and partial
rendering is not available on Skia's wgpu surface, which clears every frame and reports a
buffer age of 0.

### One draw per requested frame
With pipelines cached, each preview picture still cost two redraws: 5 pictures a second gave
9.7 redraws, 28 gave 51. Meters, stats and animations were ruled out. The cause is Slint's
timer-based frame throttle (Windows and X11): its timer asked winit for a redraw, then checked
whether a redraw was still pending. winit delivers `RedrawRequested` later, so it still was, the
timer ran one more tick and asked again, and `RedrawRequested` always draws. Clutch patches
`i-slint-backend-winit` (`vendor/i-slint-backend-winit`, through `[patch.crates-io]`) so the
timer checks before asking and stops once the frame is drawn.

Debug build, off-screen 1920×1009 window in background mode: 28.4 redraws a second for 28.6
pictures (was 51), and the UI thread at 131 ms/s (was about 254). Letting the meters and stats
wait for the next picture's redraw saved under one redraw a second once each request drew once,
so it was not kept.

### Audio encoding
The encoder thread (about 64–69 ms/s in the benchmark) is mostly AAC, not video: NVENC takes
the frames on the GPU, and the benchmark recording carries four AAC tracks (the mix plus three
per-source tracks). Encoding the recording's own audio, one core, 192 kbps, per second of
audio per track: FFmpeg's AAC with its default two-loop search 12.8 ms, with its fast search
6.4 ms, Windows Media Foundation's AAC 6.7 ms, libopus 9.1 ms, and FFmpeg's AAC at 128 kbps
16.2 ms (a lower bitrate makes the search work harder). A silent track costs about 3 ms.

AAC now uses Media Foundation's encoder on Windows at the bitrates it supports (96, 128, 160
and 192 kbps), with 16-bit samples, which is what it takes. Other bitrates, other platforms,
and a Media Foundation encoder that won't open use FFmpeg's AAC with the fast search. Opus is
unchanged. About 25 ms/s saved with four tracks.

### Capture at the canvas rate
Already in place from `improve-pipeline-performance`: the capture session's minimum update
interval is half the canvas frame time (Windows 11 24H2 and later), and frames inside the copy
interval are released without a copy. Half, not the full frame time: with a minimum near the
frame time, a game's frames arrive on average later than the canvas ticks, and frames repeat.
The callback now checks the copy interval right after taking the frame, before reading its
surface and size, so skipped frames cost one lock instead of several COM calls.

### What each GPU device costs (task 5.2)
Debug test process, private memory, measured from outside while each device was opened in
turn: the first Direct3D 12 (wgpu) device +153 MB (it also loads and starts the driver), the
second +68 MB, each Direct3D 11 device (encoder, capture interop) +12–13 MB.

- The UI and engine devices stay separate: the split (`fix-gpu-contention`) stopped the video
  thread from stalling behind UI presents.
- Most of a wgpu device's own cost on DX12 was its shader-visible descriptor heap, sized from
  `max_non_sampler_bindings` (1,000,000 by default). At 131,072 the two wgpu devices cost
  50 MB less (155 → 132 and 224 → 174 MB cumulative); 16,384 would save 11 MB more. The app
  and the GPU and engine test suites ran at 4,096 without an error, so 131,072 leaves wide
  headroom.
- Merging the capture and encoder D3D11 devices (5.1) would save about 13 MB.

### Rings and canvases (task 5.3)
Benchmark scene (one 1080p canvas, a full-screen game capture), GPU allocations by item:
- Canvas textures: three `Rgba16Float` canvases per canvas, 47 MB at 1080p, even though a
  lone full-canvas source is converted straight from the capture (pass-through) and never
  composited. They now live with the video thread's canvas state and are made on the first
  composited frame, then kept for the canvas's life (like transition targets and readback
  rings, made once on the video thread when first needed; nothing is allocated per frame).
  `CanvasFrame` no longer exposes the canvas texture; nothing outside the video thread read it.
- Capture frame pool: three buffers stay. Frames go back to the pool once their copy is
  queued, not finished, so with two Windows could draw into a buffer still being copied.
- Capture ring: four slots stay. With a game keeping the GPU busy, release fences lag and the
  spare slot avoids skipped frames.
- Preview textures are made at the canvas size; sizing them to the shown preview is task 5.6.

### Preview size (task 5.6, not done)
Sizing the preview textures to the shown preview would save about 20 MB in the benchmark
scene, but the preview is drawn as a second target of the full-size encoder conversion (one
pass for both). A smaller preview needs its own pass every frame, and the color picker's
magnifier reads preview pixels. Left open until memory elsewhere is exhausted.

### Benchmark, 2026-12-05 1:27 AM
Release build at 7ee568c (one draw per frame, Windows AAC, smaller descriptor heaps; not yet
the deferred canvas textures). Apex, Discord and other apps open. CPU 1.52% (p95 1.93%),
private memory 661 MB, 0 of 22,291 frames skipped. Per thread: UI 161 ms/s (196 before),
encoder 49 (69), video 41 (13), NVIDIA driver threads 26 (18), capture 19 (18). Memory fell
11 MB against the 50 MB the descriptor heaps saved in isolation, and the video thread rose;
both fit a run without pass-through at a larger capture size, which the log could not show
then (now logged at info level).
