## 1. Settings
- [x] 1.1 `AudioConfig.push_to_talk: Option<PushToTalk { key, mode, release_ms }>`, serde default,
  round-trip and old-collection tests; undoable through the existing source audio command
- [x] 1.2 Key conflicts: warn when a macro or app hotkey uses the same key

## 2. Audio
- [x] 2.1 Hotkey hook: key down and up for push to talk keys (Windows and Linux), held state per
  source in an atomic; Talk button writes the same state. Linux and macOS follow the key only
  while Clutch is in front (no system-wide key state there yet)
- [x] 2.2 Mixer gate: per-source level ramped over a few ms, release delay, on top of volume and
  mute; stream, recording and monitoring; no allocation on the real-time thread
- [x] 2.3 Tests: held / released / delay, muted stays muted, saved volume and mute unchanged,
  push to mute

## 3. UI
- [x] 3.1 Sound settings: Push to talk / Push to mute, key picker, release delay
- [x] 3.2 Talk button in the mixer and on the Live deck; deck mic pill shows PUSH TO TALK and
  lights while open
- [x] 3.3 Knob drag: left/right as well as up/down, larger axis wins
- [x] 3.4 `ValueSlider`: optional default and a reset icon shown while the value differs
- [x] 3.5 Reset icons on the mixer knob, volume, balance, sync offset and every audio filter
  setting; Reset for a source's sound settings, each filter, and the mixer (with a confirm); one
  undo step each
- [x] 3.6 Tests: each reset restores the default and undoes in one step
- [ ] 3.7 Real check: push to talk in a game while streaming and recording

## 4. Remote
- [x] 4.1 MCP `set_push_to_talk` and the source views; obs-websocket input settings show it

## 5. Docs
- [ ] 5.1 Website sound page; TESTING.md steps (with the release)
