# Tasks: fit-encoding-to-gpu

## 1. Know the numbers
- [x] 1.1 Log each encode's canvas, size, fps, preset and bitrate, and the dropped share in overload alerts
- [x] 1.2 Credit codecs to the right GPU in the hardware line; test with NVENC without AV1 next to QuickSync with it
- [x] 1.3 Encoder speed test in a child process (one and two sessions per preset), cached until drivers change
- [x] 1.4 `CLUTCH_SIMULATE_HW` entry for encoder speed and engine count

## 2. Load
- [x] 2.1 List the encodes a setup would run, shared ones once, with each one's cost
- [x] 2.2 Load per encoder; tests for one and two engines, two canvases, shared and separate destinations

## 3. Optimize
- [x] 3.1 Fit the setup in order: share, faster preset, 720p, half fps; tests from a slow to a fast GPU
- [x] 3.2 Show the load before and after in the confirmation

## 4. Going live
- [x] 4.1 Warning with Optimize when the load is too high; never blocks
- [x] 4.2 Overload advice from the setup instead of the fixed text

## 5. Check
- [x] 5.1 Build and tests
- [x] 5.2 In-app check with simulated slow, medium and fast encoders (`CLUTCH_SIMULATE_HW=encoder-fps=270,engines=1`)
- [ ] 5.3 Real hardware: RTX 3080 with two canvases, GTX 1650 Ti laptop, RTX 4070 Ti SUPER; adjust the 70% limit
