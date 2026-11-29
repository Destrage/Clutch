# Change: Choose the graphics card, and encode on a different one

## Why
Clutch asks for the "high performance" GPU and runs compositing, capture and encoding on it.
There is no way to change that. This hurts on:
- **Hybrid laptops** (for example a GTX 1650 Ti with Intel UHD): the screen is usually wired to
  the integrated GPU, so display capture on the discrete GPU copies every frame across, and
  Clutch competes with the game for the discrete GPU.
- **Low-end PCs:** letting the integrated GPU's encoder (QuickSync, AMD VCN) encode while the
  game keeps the discrete GPU is one of the cheapest ways to stream without losing game fps.
- **Desktops with two GPUs**, where one is meant for the game and one for streaming.

A free choice is also easy to get wrong (black display capture, extra copies that cost more
than they save), so the default stays automatic and the choice explains its trade-off.

## What Changes
- **Graphics card** on Settings → Performance: **Automatic (recommended)** or any GPU by name.
  It applies after a restart, which the row says. The chosen GPU is remembered by its name and
  vendor/device id, not by its index.
- **Smarter Automatic:** prefer the GPU that drives the main display (screen capture then needs
  no copy between GPUs, and on a hybrid laptop the discrete GPU stays free for the game), unless
  that GPU has no hardware encoder and another GPU does; when the main display's GPU isn't known,
  the discrete GPU with an encoder. The choice and the reason are logged and shown on the
  Performance page ("Using Intel UHD Graphics 630: it drives your main screen"). The row only
  shows on PCs with two or more GPUs.
- **Warning** under the row when the chosen GPU doesn't drive the main display: "This card doesn't
  drive your main screen, so screen capture copies each frame over from the card that does."
- **Encoder on another GPU:** the encoder lists name each hardware encoder's GPU when the PC has
  more than one (for example "Intel QuickSync H.264 (Intel UHD Graphics 630)" while compositing
  on NVIDIA). Such an encoder takes its frames through system memory: the compositing GPU
  converts and scales each output frame once, at output size, the CPU reads it back and the
  encoder uploads it to its own GPU. Encoders on the compositing GPU keep taking frames on the
  GPU. (A cross-adapter shared texture would skip the readback, but needs per-vendor interop
  and fences between two D3D devices; it can follow if the readback shows up in profiles.)
- **Missing GPU:** if the chosen GPU isn't there at startup (external GPU unplugged, driver
  failure), Clutch uses Automatic and shows a toast once.
- **Optimize for this PC** on a hybrid laptop (the integrated GPU drives the screen and a
  discrete GPU is there) sets recording and streams to the integrated GPU's encoder when it has
  one, and lists that change like the others. Elsewhere the encoder stays Automatic.

## Out of scope
- Different GPUs per canvas.
- Switching GPU without a restart.

## Impact
- Affected specs: `performance` (ADDED: Graphics Card Choice, Encoding on Another GPU).
- Affected code: `crates/estream-gpu/src/context.rs` (adapter enumeration and selection),
  `crates/estream-capture/src/windows/capture.rs` (per-device caches keyed by instance too;
  capture interop already follows the engine's adapter),
  `crates/estream-media` (GPU frames only for encoders on the compositing GPU),
  `apps/estream/src/performance.rs` (probe per GPU, recommendation),
  `apps/estream/src/settings.rs` and the Performance page.
- Builds on `add-performance-profiles`; complements `add-low-end-profile`.
- Shared work: branch `add-gpu-selection`.
