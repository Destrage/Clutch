# Tasks: improve-clip-library

## 0. Before
- [ ] 0.1 Finish and archive `add-recordings-view` (its last task is the in-app check)

## 1. Tabs
- [x] 1.1 Clips | Recordings switch at the top of the view; remembered in settings
- [x] 1.2 Show filter without "Recordings": All/Automatic/Manual/Favorites for clips,
      All/Favorites for recordings

## 2. Tags
- [x] 2.1 `ClipMeta::tags` (serde default), library helpers to add/remove a tag and list all tags
- [x] 2.2 Details panel: tag chips, add field with suggestions, remove on a chip
- [x] 2.3 Tag filter next to the Game filter (both libraries)

## 3. Multi-select
- [x] 3.1 Selection set in `ClipsUi`: Ctrl+click, Shift+click range, Ctrl+A, Esc
- [x] 3.2 Selection panel: count, Favorite/Unfavorite, Add tag, Remove tag, Make a montage
      (clips), Delete (press twice)
- [x] 3.3 Deleting many clips reports the files that couldn't be removed (and removes their
      scrub frames and marker files)

## 4. Views
- [x] 4.1 List view rows (thumbnail, title, game, tags, length, date, size); Grid/List switch
      remembered in settings
- [x] 4.2 Preview strips: small frames made in the background on first hover, cached under
      Clutch's cache folder (keyed by path, size and modified time), dropped with the clip
- [x] 4.3 Grid thumbnails scrub through the strip with the pointer's position

## 5. Check
- [x] 5.1 Tests: tags round-trip in the sidecar, tag listing, strip cache keys; clippy
- [ ] 5.2 In-app: tabs, tag filter, multi-delete of clips and recordings, montage from a
      selection, list view, scrub preview
