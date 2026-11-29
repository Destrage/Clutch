# performance Specification

## Purpose

How much recording, clips and streaming cost a game and the connection: performance profiles, Optimize for this PC, and stream bitrates fitted to the measured upload speed.

## Requirements

### Requirement: Upload Speed Test
The studio SHALL measure the connection's upload speed when the user runs Optimize for this
PC, opens the Go Live box to add a destination, or clicks Test again on the Performance page,
and SHALL NOT measure otherwise or while streaming. The result and its time SHALL be saved and
shown on the Performance page. If the test can't complete, the studio SHALL say so and keep its
other recommendations.

#### Scenario: Optimize measures the upload
- **WHEN** the user clicks Optimize for this PC
- **THEN** the upload speed is measured first and shown with what was found about the PC

#### Scenario: Live
- **WHEN** the user is streaming and opens the Performance page
- **THEN** Test again is unavailable and Optimize uses the last saved result

#### Scenario: Offline
- **WHEN** the test server can't be reached
- **THEN** the Performance page says the upload couldn't be tested, and the bitrates follow the
  platform table as before

### Requirement: Bandwidth-Aware Stream Bitrate
When an upload result exists, the recommended video bitrate of each enabled stream destination
SHALL fit its share of the upload. That share is the lower of 75% of the measured speed and the
measured speed minus 1.5 Mb/s, split evenly between the enabled destinations, less each
destination's audio bitrate. The bitrate SHALL NOT exceed the platform's ceiling for the
destination's canvas, and SHALL NOT go below 1.5 Mb/s. A custom server's bitrate SHALL only ever
be lowered.

#### Scenario: Fast upload to YouTube
- **WHEN** the upload measures 100 Mb/s and the only destination is YouTube at 1080p60
- **THEN** its recommended bitrate is YouTube's ceiling for 1080p60

#### Scenario: Slow upload
- **WHEN** the upload measures 5 Mb/s and the only destination is Twitch at 1080p60 with 160 kb/s audio
- **THEN** its recommended bitrate is 3340 kb/s

#### Scenario: Two destinations share the upload
- **WHEN** the upload measures 20 Mb/s and Twitch and Kick are both enabled at 1080p60
- **THEN** each gets at most half of 15 Mb/s less its audio, capped at 6 Mb/s for Twitch and
  8 Mb/s for Kick

### Requirement: Bitrate Reasons and Upload Warnings
Each recommended bitrate change SHALL say whether the upload or the platform's ceiling set it.
When a destination's share is below what its canvas needs for a clear picture, the studio SHALL
suggest a lower resolution or frame rate, and SHALL NOT change the canvas itself.

#### Scenario: Upload is the limit
- **WHEN** the upload measures 5 Mb/s and the only destination is Twitch at 1080p60
- **THEN** the bitrate change is marked as limited by the upload, the optimizer suggests 720p or
  30 fps, and the canvas stays 1080p60

#### Scenario: Network alert while live
- **WHEN** the network can't keep up with a destination streaming at 6000 kb/s that gets 4 Mb/s through
- **THEN** the alert offers 3200 kb/s for that destination, used the next time the user goes live

#### Scenario: Platform is the limit
- **WHEN** the upload measures 100 Mb/s and the only destination is Twitch
- **THEN** the bitrate change is marked as the platform maximum

### Requirement: Output Scaling
Recording, the replay buffer and each stream destination SHALL each be able to encode at the
canvas size, 720p or 480p, and at the canvas frame rate or half of it, without changing the
canvas, its scenes or the preview. Scaling SHALL run on the GPU.

#### Scenario: 720p30 stream from a 1080p60 canvas
- **WHEN** a destination is set to 720p at half fps on a 1920 × 1080, 60 fps canvas
- **THEN** the stream is encoded at 1280 × 720 and 30 fps while the recording and preview stay at 1080p60

#### Scenario: Half fps on a 30 fps canvas
- **WHEN** an output is set to half fps on a 30 fps canvas
- **THEN** it is encoded at 30 fps, since only canvases of 48 fps or more are halved

### Requirement: Low-End PC Profile
The system SHALL offer a Low-end PC profile, lighter than Gaming, that encodes outputs at 720p
and half the canvas fps with the fastest encoder preset, uses a 30 s replay buffer, and draws
the preview at 15 fps while live or recording. On applying it, the system SHALL list heavier
features in the current setup as optional changes that are off by default.

#### Scenario: Suggestions not applied by default
- **WHEN** the user applies Low-end PC on a setup that uses strong noise suppression
- **THEN** the confirmation offers to switch it to standard, unticked, and noise suppression is unchanged unless the user ticks it

### Requirement: Low-End PC Recommendation
Optimize for this PC SHALL recommend Low-end PC for PCs without a hardware encoder and with 4
cores or fewer, with under 8 GB of memory, or with only an integrated GPU that cannot encode
HEVC. The lighter-profile action on overload alerts SHALL step from Gaming to Low-end PC.

#### Scenario: Old laptop
- **WHEN** Optimize for this PC runs on a 4-core laptop with 8 GB and only an integrated GPU that has no HEVC encoder
- **THEN** it recommends Low-end PC and lists each setting it will change, before and after

#### Scenario: Stepping down from Gaming
- **WHEN** an encoder-overload alert appears during a game while the Gaming profile is active
- **THEN** its "Use a lighter profile" action switches to Low-end PC after confirmation

### Requirement: Simulated Hardware
For development and testing, the system SHALL read `CLUTCH_SIMULATE_HW` and, when set, report
the given cores, memory and GPU type from the hardware probe and hide hardware encoders when
asked. The log and the Performance page SHALL say that the hardware is simulated.

#### Scenario: Simulate a PC without hardware encoders
- **WHEN** Clutch starts with `CLUTCH_SIMULATE_HW=cores=2,memory=4,no-hw-encoders`
- **THEN** the Performance page shows "Simulated hardware", no hardware encoder is offered, and Optimize recommends Low-end PC

### Requirement: Graphics Card Choice
On PCs with two or more GPUs, Settings → Performance SHALL offer the graphics card Clutch
composites on: Automatic (the default) or any GPU in the PC by name. The choice SHALL apply after a restart. Automatic SHALL
show which GPU it picked and why. When the chosen GPU doesn't drive the main display, the
setting SHALL warn that screen capture copies frames between GPUs. When the chosen GPU is
missing at startup, Clutch SHALL use Automatic and say so once.

#### Scenario: Pick the integrated GPU
- **WHEN** the user on a hybrid laptop picks the integrated GPU and restarts
- **THEN** compositing and display capture run on the integrated GPU and the Performance page names it

#### Scenario: GPU removed
- **WHEN** the chosen GPU is an external GPU that is unplugged at startup
- **THEN** Clutch starts on the Automatic choice and shows a toast saying the chosen card wasn't found

### Requirement: Encoding on Another GPU
The encoder lists SHALL include hardware encoders on other GPUs than the one Clutch composites
on, named with their GPU when the PC has more than one. Using one SHALL hand each output frame
to that GPU once, at output size, through system memory. On a hybrid laptop with an integrated encoder, Optimize for this PC SHALL recommend it.

#### Scenario: QuickSync while compositing on NVIDIA
- **WHEN** Clutch composites on the discrete NVIDIA GPU and the user picks "Intel QuickSync H.264 (Intel UHD Graphics 630)" for the stream
- **THEN** the stream is encoded by the Intel GPU and the NVIDIA GPU's encoder is not used
