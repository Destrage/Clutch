# Change: Turn a camera off without deleting its source

## Why
A camera stays on for as long as its source is in the open setup, even while the source is hidden or only
in a scene that isn't on air. The only way to turn it off is to delete the source from every scene, which
also loses its avatar, crop and filters (asked by the user, 2026-12-29). The log also doesn't say when a
camera stops, so "is Clutch still using my camera?" can't be answered from it.

## What Changes
- **Turn camera off / Turn camera on** in a camera source's settings and in its menu in the source list.
  Off closes the device, so other apps can use it. The source keeps its place and all its settings.
- The switch works on the camera, not on one source: every source in the setup that uses the same camera
  goes off and on together, as one undo step.
- The choice is saved with the setup. A camera that is off stays off after a restart or a setup switch.
- While off, the source shows nothing (no last picture and no avatar) and says "Camera is off". That is
  not a fault, so there is no health alert or preview notice. The check before going live does list it.
- Undo or redo that would turn a camera back on while streaming, recording or using the virtual camera
  asks first.
- The log says when a camera has stopped, as it already does when one starts.

## Impact
- Affected specs: video-sources, studio-ui (added requirements).
- Affected code: `crates/estream-core` (a source status for "off"), `crates/estream-capture` (camera sources
  on Windows and Linux), `apps/estream` (settings, source menu, go-live check, undo question).
- Cost: none while on. Off saves the camera's capture, conversion and face tracking.
- Older versions ignore the setting and turn the camera on.
- Not included: turning cameras off by themselves while hidden or off air (coming back takes a moment, and
  the picture would be missing at each scene switch); a hotkey, macro step or remote control for it; the
  webcam's microphone, which is an audio source of its own.
