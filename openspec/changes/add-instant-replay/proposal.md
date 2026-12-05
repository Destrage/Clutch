# Change: Instant replay on stream

## Why
Something great happens in the game (a clutch round, a lucky shot, a fail) and viewers want to
see it again. Clutch already keeps a replay buffer and saves the last seconds with a hotkey,
but the saved clip only goes to the library. Showing it on stream means leaving the game,
finding the file, adding a media source, playing it and switching back, which nobody does mid-match.

## What Changes
- **Replay hotkey** (off until the user turns on Instant replay; needs the replay buffer).
  One press takes the last N seconds (10 by default) from the buffer and plays it on stream,
  then Clutch goes back to live by itself.
- **Where it plays:**
  - **In place of the game** (default): the replay takes the game capture item's spot in the
    live scene, so the camera, chat, alerts and overlays stay. On a vertical canvas it fills the
    game's spot the same way the live game does.
  - **Full screen:** a Replay scene per canvas, entered and left with the setup's transition.
- **Replay badge:** a small "Replay" tag and progress bar over the replay (built-in, restyled by
  kits and pages through the `replay` event from `add-clutch-pages`).
- **Slow motion** (optional): the last part of the replay at half speed.
- **Back to live:** when the replay ends, or at once when the hotkey is pressed again.
- **Sound:** the replay plays its game sound; the live microphone keeps going and the replay's
  own microphone is left out, so the streamer isn't heard twice. Live game sound is lowered
  while the replay plays.
- **Kept as a clip:** every replay shown is also saved to the clip library, tagged "Replayed".
- **Macros, API, MCP:** a "Play instant replay" step and request, so Stream Deck buttons and
  chat commands can use it. A "Replay ended" trigger.

## Out of scope (later)
- Automatic replays after game events (match win, ace), with a cooldown. The event feed exists;
  this is a follow-up once the manual replay feels right.
- Replaying from a chosen point (scrubbing the buffer before playing).
- Keeping the recording free of replays (the recording shows the canvas, as streamed).

## Impact
- Affected specs: clips, automation.
- Affected code: `apps/estream/src/app.rs` (replay flow, hotkey), `crates/estream-media`
  (`clip_player.rs`/`player.rs` as a live source fed from the saved buffer clip),
  `crates/estream-engine` (temporary item content swap as a command that is not added to undo),
  `crates/estream-audio` (ducking live game sound, leaving out the replay's mic track),
  `crates/estream-automation`, `crates/estream-api`, clip settings UI.
- Needs the replay buffer to record source audio tracks separately (`add-source-audio-tracks`,
  done) so the microphone can be left out.
