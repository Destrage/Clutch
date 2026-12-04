# femtovg 0.27.0, patched for Clutch

Unmodified femtovg 0.27.0 from crates.io (MIT OR Apache-2.0), except for one change in
`src/renderer/wgpu.rs`:

- The wgpu renderer's pipeline cache dropped every pipeline that a flush did not use.
  Slint flushes more than once per frame: layers are rendered to textures, then the window is
  rendered. Each flush therefore evicted the other flushes' pipelines, so every pipeline was
  rebuilt on every frame, with naga translating shaders to HLSL and Direct3D 12 compiling
  them. A pipeline is now dropped only after `PIPELINE_IDLE_FLUSHES` (300) flushes without
  use.

Measured in Clutch (debug build, a 1920×1009 window redrawing about 40–50 times a second): CPU
per redraw went from 16.6 ms to 2.5 ms, and the UI thread from 757 to 254 ms of CPU per second.

Remove this patch (the `[patch.crates-io]` entry in the workspace `Cargo.toml` and this
folder) once Slint uses a femtovg release that keeps pipelines across flushes.

`Cargo.toml` also allows the `unused_imports` and `dead_code` lints, which upstream code
triggers with Clutch's features (a crates.io copy wouldn't print them).
