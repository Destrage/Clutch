# Tasks: improve-clip-library

## 0. Before
- [ ] 0.1 Finish and archive `add-recordings-view` (its last task is the in-app check)

## 1. Tabs
- [ ] 1.1 Clips | Recordings switch at the top of the view; remembered in settings
- [ ] 1.2 Show filter without "Recordings": All/Automatic/Manual/Favorites for clips,
      All/Favorites for recordings

## 2. Tags
- [ ] 2.1 `ClipMeta::tags` (serde default), library helpers to add/remove a tag and list all tags
- [ ] 2.2 Details panel: tag chips, add field with suggestions, remove on a chip
- [ ] 2.3 Tag filter next to the Game filter (both libraries)

## 3. Multi-select
- [ ] 3.1 Selection set in `ClipsUi`: Ctrl+click, Shift+click range, Ctrl+A, Esc
- [ ] 3.2 Selection panel: count, Favorite/Unfavorite, Add tag, Remove tag, Make a montage
      (clips), Delete (press twice)
- [ ] 3.3 Deleting many clips runs off the UI thread and reports files that couldn't be removed

## 4. Views
- [ ] 4.1 List view rows (thumbnail, title, game, tags, length, date, size); Grid/List switch
      remembered in settings
- [ ] 4.2 Preview strips: small frames made in the background on first hover, cached under
      Clutch's cache folder (keyed by path, size and modified time), dropped with the clip
- [ ] 4.3 Grid thumbnails scrub through the strip with the pointer's position

## 5. Check
- [ ] 5.1 Tests: tags round-trip in the sidecar, tag listing, strip cache keys; clippy
- [ ] 5.2 In-app: tabs, tag filter, multi-delete of clips and recordings, montage from a
      selection, list view, scrub preview
