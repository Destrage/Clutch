# Design: Let the Record button record only sources

## Decisions
- **One setting, not a second button.** `sources_only` in the recording settings. The sources are chosen
  with the switch that exists already, so there is one list to keep.
- **Nothing marked: don't start.** Recording the canvas instead would write something the user turned off,
  at a cost they didn't plan for. Remote controls get an error for the same reason.
- **Some can't start:** the others are recorded and the message names the missing ones, as now.
- **The first source stands for the recording** where one file is needed: the size and speed in the status
  bar, the markers and the last recording for remote controls. If it ends early, the next one takes over.
- **When the last source ends** (deleted, or its file failed), the recording ends too.
- **A failed file ends only that source**, not the recording.
- The canvas chosen for recording still gives the full mix and the frame rate.
