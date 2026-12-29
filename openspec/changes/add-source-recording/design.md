# Design: Record a source to its own file

## Context
- Every source runs once and all canvases share its picture, also while it is hidden.
- Encoders read a canvas through `VideoConsumer` (canvas, size, frame rate). The pictures stay on the GPU
  for hardware encoders.
- A canvas that shows exactly one source at 1:1 without filters is not composited: the conversion to
  the encoder's format reads the source directly (`covers_canvas`).
- Outputs with equal settings on one canvas share an encoder session, and an output that joins a running
  session gets a keyframe made for it.

## Decisions

### A source output is a small canvas the project doesn't know about
While a source is recorded, the render graph gets an extra entry with that one source, fitted to the
file's size. It lives in the engine's view state like the studio preview: not in the project, the undo
history, the canvas tabs or the remote API. It has no preview.

This reuses the frame clock, the rings, dropping and counting frames, and the direct path. A source
without filters at its own size is only converted, not drawn. With filters, or at another size, it is
one draw.

Alternative: tap the source's texture in the encoder. It needs a second path for size changes, letterboxes,
filters and pacing, and saves nothing over the direct path.

### Size and frame rate
- The size is fixed when the recording starts: the source's size then (after its filters), rounded
  down to even numbers, or fitted to 1080 or 720 lines. It is never made larger. H.264 files stay
  within 4096 pixels a side, the others within 8192: hardware encoders take no more.
- If the source changes size later (a resized window), it is fitted into the file's picture with black at
  the sides. One file never changes size.
- The frame rate is that of the recorded canvas. A camera reports its own
  rate, and one that runs at half of the canvas's or less is recorded at half. A media source doesn't:
  the next file in its list can have another rate. The setting can force half for all.
- Transparent parts become black. H.264, HEVC and AV1 from hardware encoders carry no transparency; the
  user can set another background color, such as green, for keying later.

### Sound
A canvas mix only holds sources shown on that canvas, so a hidden source would be silent. The mixer gets a
tap for one source after its filters, volume, balance and mute, whether or not a scene shows it. Muting a
microphone or game therefore also mutes it in the source's file.

Track order: the source's own sound, then the recorded canvas's full mix. Players play the first track by
default, and an editor sees both. Without own sound, the mix is the only track.

### Starting and stopping together
- Record starts the canvas and all marked sources. The outputs get one common start time, and each file's
  zero is the first frame at or after it, so they line up to within one frame.
- Each file waits until every encoder is open (two seconds at most), then all start at the first frame
  after that moment, with a keyframe.
- If a marked source can't start (unplugged camera, no picture yet), the normal recording starts anyway and
  a message names the source.
- Stop ends the normal recording and what started with it. A source started by itself keeps recording
  until it is stopped. Both use the two-step stop.
- Files of single sources are finished (remuxed to MP4) on a thread of their own.
- A source that is deleted while it is recorded ends its own file properly. One that loses its device
  records black until the device is back.

### Load
Each recorded source is one entry in `encode_load`, with its own size and rate. The check runs when a source
recording starts, and when the switch is turned on, together with the streams, replay buffer and
recording that are running. When it doesn't fit, a question names what would be too much and offers the
first of 720p, half the frame rate or both that does fit. Optimize counts source recordings but leaves
their size alone.

Every source has an encoder session of its own. If one can't keep up it drops its own frames, and the
stream and the normal recording are left alone.

At most four sources are recorded at once, so that one wrong click can't use up the encoder sessions some
graphics drivers allow.

### Files
`<recording name> (<source name>)`, in the recording folder, with characters that aren't allowed in file
names replaced. They show on the Clips page under Recordings, named after the source. The low disk space
alert counts all files being written.

### Privacy
The picture is taken after the camera's cover stage, where a raw frame doesn't exist, so the rule that an
avatar never shows the face holds by itself. The question before turning an avatar off covers streaming and
recording today; it also has to cover a recording of that camera alone.

## Risks
- **More memory:** each source keeps a ring of frames at its size. Measured in task 5.2.
- **Several encoders during a game:** measured with a game running before release (5.3).
- **Two files play the wrong track:** some players mix or ignore extra tracks. The first track is always the
  one that belongs to the picture.

## Decided with the user (2026-12-29)
- A source without sound, such as a webcam, gets the full mix.
- No hotkey per source in the first version.
