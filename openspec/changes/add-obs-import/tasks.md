# Tasks: add-obs-import

## 1. Parsing and mapping
- [x] 1.1 Locate OBS config folders per platform; list scene collections and profiles
- [x] 1.2 Parse scene collection JSON into an intermediate model (a fixture in OBS 30 format; real collections checked by hand)
- [x] 1.3 Map scenes, items, transforms, groups and nested scenes
- [x] 1.4 Map sources by kind; match devices and windows by name; placeholders for the rest
- [x] 1.5 Map audio settings and the supported filters
- [x] 1.6 Parse the profile: canvas, recording, encoder, bitrate, stream service; optional stream key
- [x] 1.7 Import report (imported, changed, skipped with reasons)

## 2. App
- [x] 2.1 Create a new setup from the import; name collisions; blocked while live or recording
- [x] 2.2 Import dialog: found collections/profiles, Choose file…, Import my stream key
- [x] 2.3 Entry points: first-run wizard link, setup menu, command palette
- [x] 2.4 Report dialog after import

## 3. Check
- [x] 3.1 Tests per mapping (fixture in OBS 30 format); import the real collections on Windows
- [ ] 3.2 Import real collections on macOS and Linux
