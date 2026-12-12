# Design: polish-studio-controls

## Scene buttons
The scene row becomes a wrapping layout: buttons have `min-width: 140px × grow` and a preferred
width that fills the row. Slint has no flow layout, so the row is computed: `per-row =
max(1, floor(row-width / (min-width + spacing)))`, then the scenes go into `ceil(n / per-row)`
HorizontalLayouts. More than two rows go into a Flickable showing two rows' height. Key labels:
`F1`–`F9` for indexes 0–8 and `⇧F1`–`⇧F9` for 9–17, skipping the clip hotkey as now. The
`fkey-index` handler accepts Shift.

## Scene keys in games
Deck F-keys stay in-app only, because grabbing F1–F9 globally would clash with games. The row gets
a trailing note "Keys work while Clutch is in front · Set game hotkeys…". The link runs a new
`automation.scene-hotkeys` action. For each scene without a macro already doing it, it creates a
macro named "Switch to <scene>" with a hotkey trigger (no key yet) and a Switch scene step, then
opens Automation on the first one. If a scene's switch macro has a key, the deck shows that key
on the button instead of the F-key, read from the existing macro list.

## Top bar
Removed: Clips (film), Automation (zap), Settings (gear), theme (sun/moon). Kept: setup, undo and
redo, palette, update, Studio mode, Reactions, Variables, virtual camera, replay, Save clip,
Record, Live deck, the stream button and Destinations. The compact formula's base drops from
1380 px to about 1180 px (measured at build time against the real row and kept in the same
expression).

## Missing sources
`problem` already exists on layers and mixer strips. A new check in the stats update walks the
program scene's visible items. Each unavailable one becomes an `AlertRow` (severity 1, title
"<name> is unavailable", advice from `problem`), and the alert also feeds the status bar's health.
The deck gets `source-problems: [{id, name}]` and shows the first as a warning chip ("Game capture
unavailable", "+2 more" when there are more). Clicking it opens Edit layout with that item
selected (the stream keeps running), where the inspector shows the problem and its settings.

## Meters and faders
`LevelMeter` draws ticks as 1 px lines at the dB positions on the same -60..0 scale, at
`text-faint` with 0.4 alpha. Clip marker: a `clipped: bool` per strip, set in Rust when the peak
reaches 1.0 and cleared by `mixer-clear-clip(id)`. Shown as a small red "CLIP" tag at the meter's
end. `Slider` gets an `hit-height` property (default its own height). Mixer faders set it to 20 px
and the track stays 4 px.

## Recording confirmation
Reuses `improve-live-guardrails`' arming logic with a second slot: `request_stop_recording
(origin)`. The record buttons read "Click again to stop" while armed.

## Status bar
Order: health dot and fps (tooltip: render time, GPU), health text, stream info, message, AI
assistant (faint), version.

## Keyboard focus
Each focusable widget wraps its TouchArea in a `FocusScope` that:
- accepts Tab focus (Slint's default focus chain follows the tree, which is reading order);
- on `Key.Return` or `" "` runs `clicked`;
- shows a 2 px `Theme.accent` border, offset 2 px, while `has-focus`.

Pointer clicks don't draw the ring: `focus-visible` is set on key focus and cleared on pointer
down. The main `FocusScope`'s global keys (Space for pan, F-keys) still work because they're
handled at the window level when no text field has focus. Tab no longer goes to that scope, and
Esc returns focus there.

## State marks
`StateMark` from `improve-live-guardrails` replaces the dots in LivePanel rows, the status bar's
stream and health dots, and MixerRow's problem marker (as a warning icon).
