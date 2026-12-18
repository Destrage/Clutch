# Change: Fit the encodes to what the GPU can encode

## Why
On 2026-12-18 a tester with an RTX 3080 streamed one canvas to Twitch and Kick and a second, custom
canvas to YouTube while playing Apex Legends. All three encoders were reported overloaded and the
stream lagged. The same kind of setup runs well on an RTX 4070 Ti SUPER. NVIDIA lists one NVENC
engine on the 3080 and two on the 4070 Ti SUPER, and about 270 fps of 1080p H.264 per engine at
preset P5 (Balanced).

Older and smaller GPUs have less room still, but Clutch treats them all alike:

- Optimize recommends Balanced for any PC with a hardware encoder, 4 cores and 8 GB of memory
  (except old integrated GPUs). It never looks at how fast the encoder is.
- Nothing counts how many encodes a setup needs, or how large they are. Each canvas, and each
  destination with its own bitrate, adds one.
- Optimize adds an encode itself: it gives Twitch 6000 kb/s and Kick 8000 kb/s, so two
  destinations on one canvas can't share an encoder.
- The overload alert advises a hardware encoder to people who already use one, and the log doesn't
  say how many frames were dropped or what was being encoded.

## What Changes
- **Encoder speed is measured**, not guessed from the GPU's name, so it covers NVIDIA, AMD and
  Intel GPUs of any age. Optimize runs a short test; the result is kept until the driver changes.
- **Encoding load**: Clutch adds up every encode the setup would run (streams, recording, replay
  buffer; shared ones once) and compares it with the measured speed, leaving room to spare.
- **Optimize fits the setup**: when the load is too high, it goes through the cheapest fixes first:
  share one encode between destinations on the same canvas, then a faster preset, then 720p
  and half the frame rate for the largest encodes. Each change is listed and confirmed as today.
- **A warning before going live** when the encodes don't fit, with Optimize one click away. It
  never blocks the stream.
- **Better overload advice**: it names what helps in this setup. A hardware encoder is only
  suggested when a software one is in use.
- **Logs** give each encode's canvas, size, frame rate, preset and bitrate, and overload alerts
  include the share of frames dropped.
- **Fix**: the hardware line credits codecs to the GPU that encodes them. It said the RTX 3080's
  NVENC encodes AV1, which came from the PC's Intel graphics.

## Impact
- Affected specs: performance (added requirements), stats-health (modified "Health Alerts", added "Overload Advice Fits the Setup").
- Affected code: `crates/estream-media` (speed test, session sharing, logs), `apps/estream`
  (`performance.rs`, `encoder_probe.rs`, Go live check, alerts), `crates/estream-health` (advice).
- Builds on `add-performance-profiles`. Existing settings change only when the user confirms.
- Not included: the YouTube broadcast lost after a quick restart, seen in the same logs.
