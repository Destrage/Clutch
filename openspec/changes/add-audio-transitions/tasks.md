## 1. Settings
- [x] 1.1 `Transition.sound: Option<SoundFade { length_ms: Option<u32> }>` (None = off; length None
  = same as the transition), serde default, round-trip and old-collection tests
- [x] 1.2 Undoable command to change it; MCP `set_transition` accepts it (`fade_sound`,
  `sound_ms`); obs-websocket transition requests keep it

## 2. Engine
- [x] 2.1 Audio graph: per canvas, the sources leaving / arriving / staying on a scene change; the
  old scene's sources stay in the graph until their fade ends (also after a Cut)
- [x] 2.2 Fade timing per kind: overlap for Fade/Slide/…, around the transition point for a
  stinger, 500 ms default for Cut; equal-power curve
- [x] 2.3 Per-node, per-canvas fade level in the mixer: ramped per sample, no allocation on the
  real-time thread, on top of volume and mute; a new change starts from the current level
- [x] 2.4 Tests: music only in the old scene, same source in both, global untouched, muted stays
  muted and saved volume/mute unchanged, Cut, stinger, second change mid-fade, two canvases

## 3. UI
- [x] 3.1 Transition settings: "Fade the sound" switch and length (Same as the transition / ms)
- [ ] 3.2 Real check: Starting Soon → Live → Be Right Back with music on the stream output

## 4. Docs
- [ ] 4.1 Website transitions page; TESTING.md steps (with the release)
