# Change: Add clips to a montage you've already made

## Why
Clips can only go into a montage when it is made. The editor can trim, move, split and delete them,
but not add one. A forgotten clip, or one saved the next day, means starting a new montage and
redoing every trim, title and transition.

## What Changes
- **Add clips…** in the montage editor, below the preview beside undo and redo, and with the **A**
  key. It opens the same page as the first step of a new montage: search, filters, sorting, range
  picking and Highlights from recordings.
- **Already in this montage:** clips that are in it are marked **In montage**. They can still be
  added again, for example for a replay.
- **Where they go:** after the selected clip, or at the end when no clip is selected. With a clip
  selected, the page offers both. New clips always stay between the intro and the outro.
- **How they go in:** each clip whole and each highlight as found, oldest first, joined with plain
  cuts and with the montage's framing. The clips already there keep their trims, speed, volume,
  framing and transitions.
- **One undo step.** Afterwards the first added clip is selected and the playhead is at its start.
- **Back** returns to the editor with nothing changed.

Titles and music stay at the times they have, as when a clip is moved or deleted today.

## Out of scope
- Cutting the added clips to the beat or to a target length. That stays part of making a montage.
- Adding from the Clips page to a montage chosen there. It could follow later.
- Adding video files that aren't in the clip library or the recording folder.
- Dragging clips onto the timeline.

## Impact
- Affected specs: `montage`
- Affected code: `apps/estream/src/montage.rs`, `src/clip_picker.rs`, `ui/montage.slint`,
  `ui/types.slint`. The montage file format doesn't change.
