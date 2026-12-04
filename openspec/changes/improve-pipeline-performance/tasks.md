## 1. Measure
- [x] 1.1 Recording benchmark (`bench.ps1`, `run-pair.ps1`, `compare.ps1`) with a README and the 2026-10-25 baseline, kept in the private `clutch-bench` repository
- [x] 1.2 Per-stage video thread timings (tick, filters, render, convert, submit, deliver) as rolling averages and p95 in the stats panel and `GetStats` log, without allocating on the video thread
- [x] 1.3 Take a memory breakdown of the bench scene (VMMap + D3D12 allocations) and note the largest items in this change's design

## 2. Capture without CPU waits
- [x] 2.1 Shared D3D11/D3D12 fence on the capture interop device; capture copies signal it instead of `flush_and_wait`
- [x] 2.2 Engine queue waits on the newest fence value of the slots a frame samples; slot reuse waits for the engine's reading frame to finish (non-blocking check, frame dropped if no slot is free); ring of 4, WGC pool of 3
- [x] 2.3 Fallback without D3D11.4 fences: wait for the copy as before, sleeping between polls instead of spinning (see design.md for why not a query handoff)
- [x] 2.4 Capture rate cap: `MinUpdateInterval` where supported plus early frame release, at half the video thread's measured frame interval
- [x] 2.5 Tests: interop test for fence ordering; unit tests for the rate cap and busy slots; bench shows the capture thread no longer spinning
- [x] 2.6 Audio and video threads sleep to their deadline instead of spinning the last 1.5 ms (measured 11.6% → 0.3% of a core at 100 Hz, p99 wake 0.76 ms; frames keep their slot timestamps); noise suppression denoises a mono mic once instead of per channel

## 3. GPU frames to hardware encoders
- [x] 3.1 Spike: can wgpu 30 render to NV12 plane views on DX12? Record the answer in design.md
- [x] 3.2 Shared R8/RG8 plane slots per canvas (created on D3D12 with simultaneous access, opened in D3D11, rendered by wgpu), copied by a D3D11 pass-through shader into FFmpeg NV12 textures after a shared fence
- [x] 3.3 FFmpeg D3D11VA device context over our D3D11 device and a frames context per encoder (FFmpeg's own pool, render-target bind flag); slots are reused once every frame holding them is dropped and the copy's release fence passed
- [x] 3.4 Video consumers receive GPU frames (planes handle + fence value) when their encoder takes D3D11 frames; NVENC and AMF
- [x] 3.5 QuickSync through a derived QSV device and frames context (CPU fallback when that fails): drivers refuse NV12 render-target texture arrays, so the planes are drawn into one NV12 texture and copied into the decoder-bound pool slice that is mapped to a QSV surface; tested on an Intel GPU against CPU frames
- [x] 3.6 Fallback to CPU frames (logged) when planes can't be created or the GPU encoder won't open; a GPU encoder that later gets CPU frames fails loudly; hidden `gpu_encode` setting
- [x] 3.7 Tests: the same frames through the GPU and CPU paths with NVENC decode to the same picture (marker band checked, off-by-one verified to fail); NVENC recording from GPU frames; engine fallback, ordering and held-slot tests with a fake export

## 4. Encode once, fan out
- [x] 4.1 Shared encoder sessions (`estream-media` `hub.rs`) keyed by engine, canvas, resolved encoder and video settings; each output has its own packet handling (file writer thread with a bounded queue that skips to the next keyframe when full, the replay ring with saves from a snapshot on a helper thread, the stream send queue)
- [x] 4.2 Keyframe requests from subscribers; new subscribers start on a keyframe forced for them, with packets rebased to their own time zero; a leaving output ends at the newest frame encoded when it left
- [x] 4.3 Recording, the replay/clip buffer and stream destinations use the hub; multistream's own grouping is gone
- [x] 4.4 Shared audio encoders keyed by codec, bitrate and track (or source)
- [x] 4.5 Encoder session count in the stats panel (encoder drops tile)
- [x] 4.6 Tests: a recording joins the clip buffer's session mid-GOP and starts on its keyframe in sync; different settings encode separately; a destination that can't connect doesn't hold up the recording sharing its encoder (reconnect keyframes go to the shared encoder, so every output gets them)

## 5. Skip unseen work
- [x] 5.1 UI publishes preview demand (one engine-wide flag); the video thread skips the sRGB preview conversion and the studio Preview render while no view shows them
- [x] 5.2 Single-source pass-through when the program scene is one unfiltered item drawing its whole source over the whole canvas at 1:1 with no transition, gradient background or effects: conversions read the capture texture (window, game and display capture, SDR) and blend its alpha over the background as the composite would, so games that leave alpha unset still match; anything else composites on the next frame
- [x] 5.3 Fused NV12 + sRGB preview conversion: when a full-size encoder conversion and the preview are due in the same frame, one pass writes the Y plane and the preview (one canvas read instead of two), then the UV pass; otherwise the preview is drawn on its own as before
- [x] 5.4 Golden-image tests: pass-through vs composite (within one 8-bit step, see-through pixels included; in the engine, an overlay switches back to the composite), fused vs separate conversion (byte for byte)
- [x] 5.5 Measure an 8-bit sRGB canvas against the 16-bit float canvas; record the result and decision in design.md (about 20% of the draw + read work: 0.016 ms per 1080p frame on an RTX 4070 Ti SUPER, 0.25 ms on an Intel UHD 770; kept at 16-bit)

## 6. UI loop
Measured first (per-thread CPU and a tick profile, your setup, 2026-10-25): the UI thread was ~31% of a core while visible and ~42% focused, but the 4 ms tick itself was under 1%. The cost was Slint redrawing the whole window for every preview picture, and handing it a new image per frame cost as much again as the redraw.
- [x] 6.1 Window visibility (focused / background / hidden) checked 4× a second: hidden = minimized, in the tray, or covered by a fullscreen game on its monitor
- [x] 6.2 Hidden: no picture or meter updates and no engine preview work (UI thread ~31% → ~3%); background: pictures at most 30 fps, meters 15 Hz
- [x] 6.3 The main and Program views show a fixed texture that each new picture is copied into on the GPU, so Slint only redraws (focused ~42% → ~21%, background ~26% → ~13%); the live scene card gets its own image 4× a second (an image redrawn in place doesn't refresh there)
- [ ] 6.4 Check every panel still updates (chat, meters, stats, outputs, scene thumbnails, the Live deck while streaming, studio mode)
- [x] 6.5 Look into the cost of one full redraw (~4 ms of CPU for a maximized window with the femtovg renderer): renderer options, or the preview in its own swap chain

## 7. Memory
- [x] 7.1 Encoder probing in a child process (`--probe-encoders`), cached in settings per Clutch version and GPU ids + driver version; callers wait for the child instead of probing in Clutch, which probes itself only if the child fails or takes over 25 s
- [x] 7.2 Re-run the memory breakdown; open tasks here for anything else over 50 MB

## 8. Verify
- [ ] 8.1 `cargo test --workspace`, `cargo clippy --workspace --all-targets -- -D warnings`
- [ ] 8.2 The recording benchmark meets the targets in proposal.md; measure the clip buffer's memory with clip mode on
- [ ] 8.3 Real setup (clip mode + recording + three destinations): 4 encoder sessions, zero dropped frames over 10 minutes
- [ ] 8.4 Windows 10 test machine (GTX 1650 Ti laptop): GPU path or a clean fallback, no stalls
