# Change: Push to talk, and sideways drag on sound knobs

## Why
Many streamers keep their microphone closed except while they speak, so game chatter, keyboard
noise and side conversations stay off the stream. Today the only way is to mute and unmute the
mic by hand or with a toggle hotkey, which is easy to forget in a fight. The sound knobs also only
follow an up-and-down drag; dragging sideways, which many people try first, does nothing.

## What Changes
- **Push to talk (per audio input):** in a microphone's sound settings, **Push to talk** with a
  key. While the key is held the mic is heard; otherwise it's silent on the stream and recording.
  A **Push to mute** mode does the opposite (heard unless the key is held).
  - The key is a global hotkey, so it works while a game has focus (the same hook as macro
    hotkeys). Clutch warns when another hotkey or macro already uses it.
  - **Release delay:** the mic stays open a moment after the key is let go (200 ms by default,
    adjustable 0–1000 ms), so the end of a word isn't cut.
  - Opening and closing take a few milliseconds of fade, so there is no click.
- **Push to talk button:** next to the knob of a mic with push to talk on, in the mixer and on the
  Live deck, a **Talk** button. Hold it (mouse or touch) to talk, the same as holding the key. It
  lights up while the mic is open, whether from the key or the button. The deck's mic pill shows
  **PUSH TO TALK** and lights the same way.
- **Mute and volume stay in charge:** push to talk is a gate on top of the source's own volume and
  mute. Holding the key never unmutes a muted mic, and push to talk never changes the saved mute
  or volume. Monitoring (what the user hears in their headphones) follows the gate too, so they
  hear what viewers hear.
- **Sideways drag on sound knobs:** dragging right raises the level and left lowers it, as well
  as up and down. The direction with the larger movement since the press wins, so a slightly
  diagonal drag doesn't fight itself. The wheel behaves as today (Ctrl on the Live deck).
- **Remote and assistants:** the MCP and obs-websocket views of a source show whether push to talk
  is on; MCP `set_push_to_talk` turns it on or off and sets the key and delay. Nothing remote can
  hold the key.

## Impact
- Affected specs: studio-ui (push to talk, knob dragging), remote-api (MCP tool).
- Affected code: `estream-project` (`AudioConfig.push_to_talk: Option<PushToTalk { key, mode,
  release_ms }>`, serde default off), `estream-audio` mixer (a per-source gate level read from an
  atomic set by the hotkey thread, ramped per block, no allocation), the global hotkey hook in
  `apps/estream` (key down/up, not only presses), `ui/sound.slint` (knob drag, Talk button),
  `ui/deck.slint` (mic pill), sound settings UI, `estream-api` (MCP tool, views).
- Settings format: the new field is optional; older collections load with push to talk off.
