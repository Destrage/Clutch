# Design: fit-encoding-to-gpu

## Measure, don't look up
A table of GPU models would need every NVIDIA, AMD and Intel part, laptop variants included, and
would be wrong for new ones. Instead, a child process (like the encoder probe) encodes generated
1080p frames for about a second per preset, first in one session and then in two at once. Two
sessions running faster in total than one shows a GPU with more than one engine.

Measured on an RTX 4070 Ti SUPER at Balanced: 297 fps in one session, 592 in two.

- Runs from Optimize and first run, never while a game, stream or recording is running.
- Cached with the encoder probe's key (Clutch version and drivers).
- Before a test has run, load is unknown: no warning is shown and Optimize uses today's rules.

## Load
Cost of an encode = width × height × fps, divided by the measured pixel rate for its encoder and
preset. The sum per encoder is the load. Encodes on different GPUs are added up separately.

The limit is 70%: games lower the encoder's real speed and frames don't arrive evenly. This number
is a starting point, to be checked on real hardware (task 5.3).

Worked example (NVIDIA's best-case figures, 3440 × 1440 assumed for the second canvas), Balanced:

| Encodes | 1080p60 equivalent | RTX 3080 | RTX 4070 Ti SUPER |
|---|---|---|---|
| 1080p60 × 2 + 3440 × 1440 at 60 fps | 4.4 | about 99% | about 46% |
| The same with Twitch and Kick sharing | 3.4 | about 76% | about 36% |

Sharing alone still isn't enough there, so Optimize would go on to the faster preset.

A single encode can't be split over two engines for H.264, so one encode must also fit on one engine.

## Sharing an encode
Destinations share when canvas, encoder, size, frame rate, preset and bitrate match. Optimize uses
the lowest of their recommended bitrates (Twitch + Kick: 6000 kb/s), only when the load is too
high: otherwise Kick keeps its higher bitrate.

## Open questions
- Do streams 4 to 6 in the tester's logs, which ran three encodes without an alert, use lower settings?
- Is 70% right for old NVENC, AMD and Intel encoders?
