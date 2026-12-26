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
- **Deleted files can come back.** Deleting clips, recordings and montages, and trimming with
  Replace, moves the file to the Recycle Bin (the system's trash) instead of erasing it.
- **Titles stay with their clip.** A title being typed is saved to the clip it was typed for when
  the field is left, and clicking a clip gives the keyboard back to the player.
- **Seek bar in small windows.** It gets its own row when the pane is too narrow for one.

## Impact
- Affected specs: `clips`
- Affected code: `apps/estream/ui/clips.slint`, `ui/app.slint`, `src/app.rs`, `src/clips.rs`, `src/montage.rs`, `src/shell.rs`,
  `crates/estream-clips/src/library.rs`
