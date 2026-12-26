# Change: Trim right under the player

## Why
The trim controls come last in the clip details, below tracks, title, tags and buttons. In a
normal window they are cut off, and nothing shows that the pane scrolls. The start and end can only
be set with the mouse, and the seek bar doesn't show which part is kept.

## What Changes
- **Trim under the player.** The trim bar, its fields and its buttons move directly below the player.
- **I and O.** I starts the trim at the playback position and O ends it there, in the pane and in
  fullscreen. The "Set" buttons name the keys in their tooltips.
- **Kept part on the seek bar.** Once a clip is trimmed, the seek bar marks the part that is kept.
- **Scroll indicator.** The details pane shows that it scrolls and how far, like dialogs do.

## Impact
- Affected specs: `clips`
- Affected code: `apps/estream/ui/clips.slint`
