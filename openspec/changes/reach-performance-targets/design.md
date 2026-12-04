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
