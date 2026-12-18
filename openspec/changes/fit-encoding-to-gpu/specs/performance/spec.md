## ADDED Requirements

### Requirement: Encoder Speed Test
Optimize for this PC and first run SHALL measure how fast each hardware H.264 encoder encodes at
each preset, with one session and with two at once. The test SHALL NOT run while a game, stream,
recording or replay buffer is running. The result SHALL be kept until Clutch or a GPU driver changes.

#### Scenario: First Optimize on an older card
- **WHEN** the user clicks Optimize for this PC and no result is stored
- **THEN** the encoder is measured before the recommendation is shown, and the next Optimize reuses the result

#### Scenario: Game running
- **WHEN** the user clicks Optimize for this PC during a game and no result is stored
- **THEN** the test is skipped and the recommendation follows the hardware rules alone

#### Scenario: Game starts during the test
- **WHEN** a game, stream or recording starts while the encoder is being measured
- **THEN** the test stops and its result is not kept

### Requirement: Encoding Load
The system SHALL work out the load on each encoder from the size, frame rate and preset of every
encode the enabled destinations run, plus the replay buffer when it runs or clip mode starts it, and
the recording while one is running. An encode shared by several outputs SHALL count once. Without a speed test result the load SHALL be unknown.

#### Scenario: Second canvas
- **WHEN** Twitch streams a 1080p60 canvas and YouTube streams a 3440 × 1440, 60 fps canvas
- **THEN** the load counts both encodes, each by its own size

#### Scenario: Shared encode
- **WHEN** Twitch and Kick stream the same canvas with the same encoder settings and bitrate
- **THEN** the load counts one encode for both

### Requirement: Optimize Fits the Encoder
When the load is above the limit, Optimize for this PC SHALL lower it by, in this order: letting
destinations on the same canvas share one encode at their lowest recommended bitrate, using a
faster preset, and encoding the largest outputs at 720p, then at half the frame rate. It SHALL stop at
the first step that fits, list every change with the load before and after, and SHALL NOT change
canvases or turn off destinations.

#### Scenario: Sharing is enough
- **WHEN** Twitch and Kick stream one canvas at 6000 and 8000 kb/s and one shared encode would fit
- **THEN** Optimize proposes 6000 kb/s for both and leaves the preset, size and frame rate alone

#### Scenario: Low-powered card with two canvases
- **WHEN** two canvases don't fit even with shared encodes and the fastest preset
- **THEN** Optimize proposes 720p for the largest encode first, and half the frame rate only when that isn't enough

#### Scenario: Fast card
- **WHEN** the same setup is within the limit on a faster card
- **THEN** Optimize keeps each destination's own bitrate, the Balanced preset and the canvas size

### Requirement: Heavier Profiles Stay As Picked
A profile heavier than the recommended one SHALL be applied without fitting it to the encoder.

#### Scenario: Quality on a slow card
- **WHEN** the user picks Quality on a card that can't carry it
- **THEN** Quality's own settings are applied, and going live shows the encoding load warning

### Requirement: Encoding Load Warning
When the user goes live and the load is above the limit, the studio SHALL warn that the graphics
card may not keep up, name the encodes that cost the most and offer Optimize. The user SHALL be
able to go live anyway.

#### Scenario: Too many encodes
- **WHEN** the user goes live with encodes above the limit
- **THEN** a warning names the largest ones and offers Optimize and Go live anyway

#### Scenario: Unknown speed
- **WHEN** the encoder hasn't been measured
- **THEN** no encoding load warning is shown

### Requirement: Codecs per Encoder
The hardware summary SHALL list for each hardware encoder only the codecs that encoder opens.

#### Scenario: Two GPUs with different codecs
- **WHEN** NVENC opens H.264 and HEVC, and QuickSync on the integrated GPU also opens AV1
- **THEN** the summary doesn't list AV1 for NVENC
