# Change: Watch clips in fullscreen, and keep the clip pane inside the window

## Why
The clip player is as wide as the details pane, with no way to watch a clip or a recording
larger inside Clutch. The pane's row of audio tracks is a single line, so with many sources the
last tracks run past the window's edge and can't be read or clicked.

## What Changes
- **Fullscreen.** A button beside the volume, F, or a double-click on the picture shows the
  selected clip or recording over the whole screen. The seek bar (with event ticks), time and
  volume stay at the bottom and hide, with the pointer, after a moment without movement while
  playing. Esc, F, a double-click or the button goes back to the window as it was.
- **Rows that wrap.** Audio tracks, tags, tag suggestions, buttons and trim fields continue on the next line when they
  don't fit, and the details pane scrolls when it is taller than the window.
- **Tracks and volume from the start.** Selecting a clip shows its audio tracks and the volume
  right away. Until now they appeared only once the clip was played.

## Impact
- Affected specs: `clips`
- Affected code: `apps/estream/ui/clips.slint`, `ui/app.slint`, `src/app.rs`, `src/clips.rs`
