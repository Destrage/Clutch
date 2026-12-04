# Change: A clip library that scales past a few clips

## Why
The Clips view was built for a handful of clips. With dozens it gets slow to work with:
recordings hide behind a "Show" filter next to "All clips" (so "All clips" looks like it
should include them and doesn't), clips can only be deleted, favorited or sent to a montage
one at a time, there is no way to group clips beyond game and favorite, and finding a moment
means opening each clip.

## What Changes
- **Clips | Recordings tabs:** a two-way switch at the top of the view picks the library.
  The Show filter keeps only filters (All, Automatic, Manual, Favorites for clips; All,
  Favorites for recordings). The last tab is remembered.
- **Tags:** a clip or recording can have any number of tags ("funny", "for montage"),
  added in its details with suggestions from tags already used. A Tag filter sits next to the
  Game filter. Tags are saved in the clip's sidecar, so they move with the file.
- **Multi-select:** Ctrl+click adds or removes a clip, Shift+click selects a range, Ctrl+A
  selects everything shown, Esc clears. With more than one clip selected the details panel
  shows the selection: Favorite / Unfavorite, Add tag, Remove tag, Make a montage (clips
  only) and Delete (press twice, as for one clip).
- **List and Grid views:** a switch between the current grid and a list (small thumbnail,
  title, game, tags, length, date, size per row). The choice is remembered.
- **Scrub preview:** moving the pointer left to right across a thumbnail (grid) shows the
  clip at that point, from a strip of small frames made once in the background and kept in
  Clutch's cache. Leaving the thumbnail shows the normal thumbnail again.

## Impact
- Affected specs: clips (the "Recordings in the Clips View" requirement from
  `add-recordings-view` becomes tabs; that change is archived first)
- Affected code: `estream-clips` (tags in `ClipMeta`), `apps/estream`
  (`clips.rs`: selection and preview strips; Clips view actions, settings for tab and view), `ui/clips.slint`
- Sidecars gain a `tags` list; older Clutch versions ignore it. No files move.
