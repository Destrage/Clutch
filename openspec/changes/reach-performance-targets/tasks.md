## 1. Measure
- [ ] 1.1 Per-thread CPU recorder (`threads.ps1`) in `clutch-bench`: CPU per thread name, unnamed threads grouped by start module
- [x] 1.2 Benchmark run with the recorder alongside (Firing Range); note each thread group's cost in design.md
- [ ] 1.3 Memory breakdown in the benchmark scene (address space by type, GPU counters, wgpu allocator report per device); note the largest items

## 2. GPU load without the wildcard counter
- [x] 2.1 Read total 3D engine load per adapter from `D3DKMTQueryStatistics` (node running time), fall back to the counter when it fails
- [x] 2.2 Test: the new figure tracks the counter within a few percent under load; the sampler thread's CPU drops (measured)

## 3. Capture at the canvas rate
- [x] 3.1 Release capture frames no canvas will use before any copy or fence work (the rate check now runs before the frame's surface is read)
- [x] 3.2 Set the capture session's minimum update interval from the fastest canvas where Windows supports it
- [ ] 3.3 Test: a 144 fps game on a 60 fps canvas does capture work 60 times a second, with no stale or doubled frames

## 4. Threads above 5% of a core
- [ ] 4.1 Fix each thread group the measurement puts above 5% of a core (audio, encoder, file writer, UI); one task per item found
- [x] 4.2 UI thread: femtovg rebuilt its render pipelines every frame; patched to keep them across flushes (`vendor/femtovg`)
- [x] 4.4 UI thread: Slint's winit backend drew every requested frame twice; patched its frame throttle to ask winit once per frame (`vendor/i-slint-backend-winit`)
- [x] 4.5 Encoder thread: AAC encoding is most of it (about 13 ms/s per track). Use Windows Media Foundation's AAC encoder at 96–192 kbps, FFmpeg's fast AAC search elsewhere; test both open and write a stream header
- [ ] 4.6 Listening check of the three AAC encoders on recorded game audio (user)
- [ ] 4.3 Encoder thread (64 ms/s, about 1 ms per frame): find and cut the per-frame cost

## 5. Devices and GPU memory
- [ ] 5.1 Capture and encoding share one D3D11 device on the engine's adapter
- [x] 5.2 Measure each GPU device's own memory cost; decide whether the UI and engine devices stay separate when the window is hidden
- [x] 5.3 Size texture rings and pools from use (capture pool and ring reviewed: both kept, see design)
- [x] 5.4 Smaller descriptor heap: `max_non_sampler_bindings` 131,072 instead of wgpu's 1,000,000 (about 25 MB per device)
- [x] 5.5 Canvas textures made on a canvas's first composited frame: a canvas that only passes one source through (a full-screen game) never holds its three 16-bit canvases (47 MB at 1080p)
- [ ] 5.6 Preview textures at the size the preview is shown, capped at the canvas size

## 6. Verify
- [ ] 6.1 `cargo test --workspace`, `cargo clippy --workspace --all-targets -- -D warnings`
- [ ] 6.2 Benchmark in the Firing Range meets the CPU and memory targets, with no dropped frames
- [ ] 6.3 Windows 10 test machine: GPU load still shows, no errors
