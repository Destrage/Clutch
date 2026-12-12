# Change: Live guardrails and glanceable state

## Why
A UI audit of the Live deck and the top bar found ways a stream can be ruined, or its state
misread, while the creator is busy in a game:

- The deck's badge reads "LIVE" in solid red while the stream is still connecting or is
  reconnecting, because the deck shows for every state except off.
- Only the deck's End stream button asks for a second click. The top-bar stream button (seen
  while editing the layout live), the `stream.toggle` hotkey and the command palette end the
  stream at once.
- While reconnecting, the top-bar button turns red and reads "Reconnecting…", which looks like a
  status or a retry. Clicking it ends the stream.
- Dropped frames and bitrate appear on the deck only as small grey text in each platform row, and
  "Connection trouble" stays grey. Only an 8 px dot changes colour.
- Platform chips and status dots tell live, connecting, reconnecting and failed apart by colour
  alone. Connecting and reconnecting are the same amber.
- Nothing large says whether the microphone is muted, and muting takes a precise double-click on
  one knob among several.
- Scrolling the mouse wheel over a knob on the deck changes that source's volume on air.
- In the mixer, Remove sits 2 px from Mute.
- Two fast clicks (a double-click by reflex) get past "Click again to end".
- The deck's top bar has no compact form. At narrow widths with several platforms, the controls
  at its right end (including End stream) get squeezed or clipped.

## What Changes
- **On-air badge:** the deck shows CONNECTING, LIVE or RECONNECTING (with the attempt number), in
  a colour and shape for each state. Only Live is solid red. While editing the layout live, the
  top bar shows the same state as a pill that can't be clicked.
- **Ending needs confirming everywhere:** every way the user ends a stream from the app (deck,
  top bar, destinations panel when it would stop the last destination, hotkey, command palette)
  asks a second time. Buttons need a second click at least 400 ms after the first and within
  4 s. Hotkeys and the palette need a second press within 3 s, and a message says so. The remote
  API, macros and the MCP server keep ending at once: they are deliberate, and obs-websocket
  clients expect StopStream to act.
- **The stream button always says what it does:** while a stream runs, connecting or
  reconnecting, the top-bar button reads "End stream". The state moves to the pill above.
- **Health that gets louder:** when a stream is congested or failing, the deck's health label
  becomes a filled amber or red pill with an icon and the worst destination's figures (for
  example "Twitch · 4.2% dropped"). A compact bitrate and dropped-frames readout sits next to the
  badge. Clicking either opens Stats.
- **State is not colour alone:** platform chips, destination rows and status dots get a shape per
  state (filled dot live, ring connecting, arrows reconnecting, triangle failed), and chips show
  the state's word whenever it isn't Live.
- **Microphone pill:** the deck's top bar shows MIC ON or MIC MUTED for the microphones in the
  mix. One click mutes or unmutes them all, and it shows the hotkey bound to the new
  `audio.mics.toggle` action.
- **No volume change by accident on the deck:** on the Live deck, the wheel changes a knob's
  volume only with Ctrl held. Off the deck, knobs keep their current wheel behaviour.
- **Remove moves away from Mute:** mixer rows move Remove into the row's right-click and ⋯ menu.
- **Compact deck top bar:** below a width threshold, Share, Studio mode and Edit layout become
  icon buttons and the platform chips fold into one summary chip. The badge, the mic pill and End
  stream never shrink.

## Impact
- Affected specs: studio-ui (Live deck behaviour), streaming (ending a stream).
- Affected code: `apps/estream/ui/deck.slint`, `apps/estream/ui/panels.slint` (TopBar,
  MixerRow, StatusBar dots), `apps/estream/ui/sound.slint` (knob wheel), `apps/estream/ui/
  overlays.slint` (LivePanel dots), `apps/estream/ui/app.slint`, `apps/estream/src/app.rs`
  (`toggle_stream`, the end confirmation, mic pill state), `apps/estream/src/actions.rs`
  (`audio.mics.toggle`).
- Related pending change: `refine-sound-controls` says scrolling a knob changes its volume. This
  change narrows that on the Live deck only, where it now needs Ctrl.
- No settings or saved files change. The remote API behaves as before.
