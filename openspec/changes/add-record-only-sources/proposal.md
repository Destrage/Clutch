# Change: Let the Record button record only sources

## Why
The Record button and its hotkey always record the canvas. Someone who only wants a clean webcam or
gameplay file has to start each source from its menu, and can't use the hotkey (asked by the user,
2026-12-29).

## What Changes
- **Settings → Recording → Record button**: "The canvas" (as now, and the default) or "Only sources in
  their own files".
- With the second choice, Record, its hotkey, macros and remote controls record the sources that have
  "Record with every recording" on, and no canvas. Everything else about a recording stays: the timer,
  the two-step stop, files that start together, markers.
- If no source is marked, or none of them can be recorded, nothing starts and a message says why.
- The Record button's tooltip and the message when a recording starts say that the canvas isn't recorded,
  so the setting can't be forgotten unnoticed.

## Impact
- Affected specs: recording, performance (added requirements). Builds on `add-source-recording`.
- Affected code: `crates/estream-media` (a recording without a canvas file), `apps/estream` (setting, load,
  stats, messages).
- Cost: less than now, since no canvas is encoded for the recording.
- Older versions ignore the setting and record the canvas.
- Not included: a separate hotkey for sources only, or a choice per recording.
