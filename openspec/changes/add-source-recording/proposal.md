# Change: Record a source to its own file

## Why
Clutch records canvases. To keep a clean webcam or clean gameplay for editing, the user has to add a
second canvas, fit the source to it and record all canvases. That records every other canvas too
(vertical, 1440p), each with its own encode, and the setup gets a canvas that is only there for the
recording. A user with several canvases asked for a lighter way (2026-12-29). Recording single sources
is also one of the project's pillars ("per-source ISO recording").

## What Changes
- **Record this source**: a right-click on a source, or its button in the inspector, records it to a file
  of its own. It works next to a recording or stream, or by itself.
- **Record with every recording**: a switch per source. The Record button then writes the canvas and those
  sources at the same time, as files that start together.
- **What is in the file**: the whole source with its filters, at its own size, wherever it is on the
  canvas and also while it is hidden. Overlays, crops and the layout are not in it.
- **Sound**: the source's own sound is a track of its own, followed by the full mix, so files can be lined
  up. A source without sound, such as a webcam, gets the full mix alone.
- **Smaller files for slower PCs**: size (own, 1080p, 720p) and frame rate (full, half) for source
  recordings in Settings → Recording. Codec, quality and format are those of the normal recording.
- **A warning before it is too much**: source recordings count in the encoding load. If the graphics card
  may not keep up, Clutch says so first. It never blocks.
- **Avatars stay on**: a camera with an avatar records the avatar, never the face, and turning the avatar
  off while that camera is recorded asks first.

## Impact
- Affected specs: recording, performance, video-sources, studio-ui (all added requirements).
- Affected code: `crates/estream-engine` (source outputs next to canvases), `crates/estream-audio` (a
  source's sound without a canvas), `crates/estream-media` (sessions and recordings of sources),
  `crates/estream-project` (the switch, saved with the source), `apps/estream` (menu, inspector, settings,
  load, Clips page).
- Cost: one encode for each recorded source, and no extra canvas. Nothing changes while no source is
  recorded.
- Older versions ignore the new switch and record as before.
- Not included: replay buffer or streaming of a single source, files with transparency, recording without
  the source's filters, and separate macro steps or remote commands. Macros and remote controls that
  start the normal recording do start the sources marked for it.
