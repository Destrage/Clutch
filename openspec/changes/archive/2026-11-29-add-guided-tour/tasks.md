# Tasks: add-guided-tour

## 1. Overlay
- [x] 1.1 Tour overlay: dimmed backdrop with a cut-out around a target rectangle, card placed beside it
- [x] 1.2 Targets (setup pill, canvas tabs, scene strip, sources, preview, inspector area, sound knobs, record buttons, Go Live) expose window geometry
- [x] 1.3 Card: title, text, Back / Next / Skip tour, step count; keyboard (arrows, Tab with focus ring, Enter, Esc) and screen-reader labels

## 2. Steps and state
- [x] 2.1 Step list with texts (`tour.rs`); steps whose part isn't on screen are left out of the count
- [x] 2.2 Use the current setup and canvas names in the text
- [x] 2.3 Start prompt after the first-run wizard; `tour_done` setting; not for upgrading users
- [x] 2.4 Close on Esc, Skip, and when streaming or recording starts
- [x] 2.5 Take the tour in the command palette and on Settings → About

## 3. Check
- [x] 3.1 Tests: step order, names, canvas texts, hidden parts, navigation
- [x] 3.2 In-app check on Windows: fresh profile (offer, keyboard through all 9 steps), restart from Ctrl+K, Esc remembered; one and two canvases; Largest text × 125% zoom
- [ ] 3.3 Check that the tour closes when a recording is started from a global hotkey (the overlay blocks the studio's own buttons)
