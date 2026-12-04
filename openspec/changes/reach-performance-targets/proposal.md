# Change: Reach the recording CPU and memory targets

## Why
`improve-pipeline-performance` set targets for the recording benchmark (one game capture,
1080p60, NVENC H.264 CBR 12 Mbps, desktop audio and mic). By the end of that change, render
time is well inside its target, but CPU and memory are not. Benchmark run 2026-12-04: release
build, RTX 4070 Ti SUPER, 20 cores, 300 s, every frame recorded, none dropped.

| Metric (average) | 0.5.0-beta.1 | 2026-12-04 | Target |
|---|---|---|---|
| CPU, process (% of 20 cores) | 3.23 | 2.51 | ≤ 0.75 |
| Private memory | 1206 MB | 709 MB | < 500 MB |
| Render time avg / p95 | 0.94 / 1.67 ms | 0.29 / 0.33 ms | ≤ 0.4 / < 0.6 ms |
| GPU 3D, process | 10.7% | 4.4% | ≤ 8.5% |

The video thread is about 0.3 ms per frame, so most of the remaining 500 ms of CPU per second
is spent on other threads. Known suspects:
- The health sampler reads total GPU load from Windows once a second with the wildcard
  performance counter `\GPU Engine(*engtype_3D)\Utilization Percentage`. That counter has one
  instance per process and engine, about 250 here. A first rough measurement through
  PowerShell suggested 100–230 ms of CPU per sample. Measured in Rust, it is 0.9 ms (see
  design.md), so it is not a major cost. It is replaced anyway, because the adapter
  statistics are cheaper and don't grow with the number of processes.
- Game capture callbacks run at the game's present rate, which can be 144 fps or more, not the
  canvas rate.
- Audio capture, mixing and AAC encoding run all the time; their cost has not been measured on
  its own.

The memory breakdown in `improve-pipeline-performance` found that most private bytes are
CPU-mapped GPU allocations. The heap itself is about 135 MB. Each GPU device (UI, engine, and
the D3D11 devices for capture and encoding) brings its own driver allocations.

## What Changes
- **Measure per thread:** a per-thread CPU recorder (thread names, and for unnamed threads the
  module each starts in) is added to the benchmark. It runs alongside the benchmark, and the
  results decide the order of the steps below.
- **Cheap GPU load:** total GPU load is read from the adapter's engine running times
  (`D3DKMTQueryStatistics`, the same numbers Task Manager shows) instead of the wildcard
  performance counter.
- **Capture at the canvas rate:** game and window capture frames that no canvas will use are
  released without work, and the capture session's minimum update interval follows the
  fastest canvas.
- **Audio and encoder threads:** fix whatever the per-thread measurement shows above 5% of a
  core, without changing what is heard or recorded.
- **Fewer devices, less GPU memory:** capture and encoding share one D3D11 device, and the
  memory each GPU device costs is measured. Texture rings and pools are sized from what is
  actually used.

Nothing users see changes: same picture, same sound, same stats. The status bar's GPU figure
comes from a different source, but it shows the same number.

## Targets
Unchanged from `improve-pipeline-performance`, measured with the same benchmark in the Firing
Range: process CPU at most 0.75% of 20 cores, private memory under 500 MB, render time and GPU
use kept inside their targets.

## Impact
- Affected specs: stats-health.
- Affected code: `crates/estream-health` (GPU load), `crates/estream-capture` (capture rate,
  shared D3D11 device), `crates/estream-media` (encoder device), `crates/estream-engine`
  (audio thread, if measured as costly), and the benchmark scripts in `clutch-bench`.
- Windows only. Linux and macOS keep their own sampling.
