# Change: Logo and layout overlays for shorts, drawn by a page

## Why
A short made in Clutch has the user's intro, outro and framing, but nothing of theirs on
screen while the clip itself plays. People want their logo there, sometimes animated, sometimes
as part of a full layout with their channel name and the clip's title. Clutch's stream templates
already do this for scenes with pages that take a logo, a name and an accent color. Shorts can
use the same kind of page.

## What Changes
- **Overlay in a short template.** A template can have one overlay: a transparent page drawn
  over the short. It is off by default, so existing templates and shorts look the same.
- **Four overlays ship with Clutch,** each laid out for 9:16, 1:1 and 16:9:
  - **Corner logo:** the logo in a chosen corner.
  - **Logo reveal:** the logo opens large in the middle, then moves to its corner and stays.
  - **Name bar:** logo, channel name and clip title on a bar that slides in and out.
  - **Frame:** a full layout, with the logo and channel name above the picture and the title
    below it, using the space the Frosted and Fit framings leave free.
- **Animation is a choice:** None, At the start, or Repeat (every so many seconds). With None
  the overlay is still for the whole clip.
- **Settings come from the page.** The overlay's `clutch.json` lists its inputs (logo, channel
  name, title, accent, corner, size, animation), shown as fields in the template editor. The
  first time an overlay is turned on, logo, channel name and accent start from the open setup's
  `logo`, `channel` and `accent` variables. Text fields can use `{title}`, `{game}` and `{date}`.
- **Your own page.** "Choose a page…" takes any HTML file, and its inputs show the same way.
  "Customize" copies a shipped overlay to a folder and uses the copy.
- **Where it shows:** over the clip only (default), or over the whole short with the intro and
  outro.
- **Preview matches the export.** Overlays follow the short's own time, so seeking works and no
  animation frames are dropped or sped up, however fast or slow the export runs.
- **Exports slow down while you stream or record,** so the stream keeps the computer. This applies to
  every montage export.
- **In the montage editor** a short opened there keeps its overlay, with a switch to remove it.

## Not in this change
- Choosing or editing overlays for ordinary montages.
- Sound or video files inside an overlay page (animated GIF, PNG and WebP images do work).
- Dragging the logo around the preview; position is a corner and a size for now.
- More than one overlay on a short.

## Impact
- Affected specs: `montage`.
- Affected code:
  - `crates/estream-montage`: the overlay in `ShortTemplate` and `Montage`; a layer drawn over
    the picture in `Renderer`, used by preview and export.
  - `apps/estream-browser`, `crates/estream-capture`: pages driven by a given time.
  - `apps/estream/src/overlay`: the page clock script, and serving overlay pages.
  - `apps/estream/templates/shorts/`: the shipped overlays.
  - `apps/estream/src/shorts.rs`, `ui/shorts.slint`: overlay fields in the template editor.
- Older settings and montages load with no overlay.
- Risk: exports with a moving overlay wait for the page on each frame, so they take longer.
  Task 1 measures this before anything else is built (see `design.md`).
