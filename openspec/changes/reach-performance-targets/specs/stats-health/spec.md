## ADDED Requirements

### Requirement: Low-Cost System Sampling
Sampling system statistics (CPU, memory, GPU load, disk space) SHALL cost at most 1% of one
CPU core on average. On Windows, total GPU load SHALL be read from the adapter's engine running
times rather than from per-process performance counter instances, falling back to the counter
when the adapter query is unavailable.

#### Scenario: Recording a game
- **WHEN** Clutch records while a game runs and the system has hundreds of GPU engine counter instances
- **THEN** the statistics sampler thread uses at most 1% of one core, and the GPU load shown matches Task Manager's figure for that GPU within a few percent

#### Scenario: Adapter query unavailable
- **WHEN** the adapter statistics query fails on a driver
- **THEN** GPU load is read from the performance counter as before
