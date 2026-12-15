# Change: Mouse buttons as hotkeys and push to talk keys

## Why
A streamer tried to set a mouse side button as a push to talk / mute key and Clutch ignored it:
the key fields only listen to the keyboard, and Windows' hotkey registration only takes keyboard
keys. Many streamers keep push to talk and quick actions on their mouse's side buttons.

## What Changes
- The middle, back and forward mouse buttons can be recorded wherever a key is set (push to
  talk, macro hotkeys, reaction pads, stop all reactions). They are named `Mouse3`, `Mouse4` and
  `Mouse5`, with or without Ctrl, Alt, Shift or Win.
- Windows: push to talk reads mouse buttons like keys (key state). Hotkeys bound to mouse
  buttons are watched by the hotkey thread (button state, edge on press, exact modifiers) since
  `RegisterHotKey` takes only keyboard keys. Mouse buttons are not taken from the game: it still
  sees the click.
- A bare mouse button is allowed for hotkeys (it doesn't block typing).
- Linux: mouse buttons aren't recordable yet; a typed `Mouse4` is reported as unavailable.

## Impact
- Affected specs: automation
- Affected code: `estream-automation` (hotkeys), app key recording (window mouse events)
