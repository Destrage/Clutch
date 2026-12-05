# Tasks: add-instant-replay

## 1. Settings
- [ ] 1.1 Instant replay settings: on/off, hotkey, length, where (in place of the game / full screen), slow motion, badge
- [ ] 1.2 Turning it on turns the replay buffer on, and says so

## 2. Playing
- [ ] 2.1 Save the last N seconds from the buffer and open it as a player source
- [ ] 2.2 In place of the game: swap the game capture item's content on every streamed canvas, restore after (not an undo step)
- [ ] 2.3 Full screen: per-canvas Replay scene with the setup transition in and out
- [ ] 2.4 Replay badge and progress; `replay` event to pages
- [ ] 2.5 Slow motion for the last part
- [ ] 2.6 Hotkey again ends the replay at once; ending always restores the live scene

## 3. Sound
- [ ] 3.1 Replay plays game tracks only, leaving out the mic track
- [ ] 3.2 Duck live game sound during the replay

## 4. Automation and API
- [ ] 4.1 Play instant replay step; Replay ended trigger
- [ ] 4.2 obs-websocket vendor request and MCP tool

## 5. Check
- [ ] 5.1 Replay on Main and Vertical at once, no dropped frames on the reference benchmark
- [ ] 5.2 Switching scenes or ending the stream during a replay restores everything
- [ ] 5.3 Replay is saved to the library tagged Replayed
