# Tasks: add-soundboard

## 1. Engine
- [x] 1.1 Soundboard audio source: decode, per-pad volume and trim, restart / stop / layer, monitoring-only pads
- [x] 1.2 Soundboard effects source: show a pad's visual at its place, size and duration with enter/exit animations (an overlay page, like Alerts)
- [x] 1.3 Stop all

## 2. Project
- [x] 2.1 Pads and pages saved with the setup; effects item added to each canvas's scenes on first use
- [x] 2.2 Export and import `.clutchsound`

## 3. UI
- [x] 3.1 Soundboard grid on the Live deck and as a studio panel; pages
- [x] 3.2 Pad editor: name, icon, colour, sound, visual, place (nine spots), canvases, behaviour, hotkey
- [x] 3.3 Drop files to add pads; move pads earlier, later or to another page

## 4. Control
- [x] 4.1 Hotkeys per pad and for Stop all
- [x] 4.2 Macro steps, obs-websocket hotkey list and vendor requests
- [x] 4.3 MCP tools: `list_sounds`, `play_sound`, `stop_sounds`

## 5. Check
- [ ] 5.1 Tests; in-app check: sound only, visual only, both, me only, two canvases, recording track routing
  (checked on Windows: panel, deck, editor, visual only and sound plus picture, Stop all, the
  Soundboard mixer source and an effects layer per canvas; still to do by ear: what the stream
  and the monitor hear, me only, track routing, the global hotkey and dropping files)
