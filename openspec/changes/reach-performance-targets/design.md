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
