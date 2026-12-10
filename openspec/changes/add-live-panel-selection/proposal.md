# Change: Choose several destinations in the Live panel and start them together

## Why
The Live panel (the chevron next to Go Live) lists every destination with its own Start button,
so going live on some of them means clicking Start on each one, and each click opens its own
Go live window. Go Live itself starts every destination that is "included in Go Live", but that
switch lives in Settings → Stream and the panel doesn't show it, so streamers don't know which
destinations Go Live will start or how to pick a different set for tonight's stream.

## What Changes
- **A checkbox on each Live panel row**, bound to the destination's existing "included in Go
  Live" setting (`DestinationConfig::enabled`). Ticking or unticking a row changes that setting
  and saves it, the same as the switch in Settings → Stream. No new setting is added.
- **Offline: the footer's main button reads "Go live on N"** (N = ticked rows) and does exactly
  what Go Live does: one Go live window with a section per ticked platform, then one stream
  start for all of them. With nothing ticked it is disabled and reads "Pick destinations".
- **While live: "Start N selected"** appears when ticked rows are off. It opens one Go live
  window covering just those destinations and adds them to the running stream together, without
  restarting the ones already live. Rows that are live keep their own Stop button, and their
  checkbox only changes whether the next Go Live includes them.
- The per-row Start and Stop buttons stay, for starting or stopping a single destination.
- The "Off · not included in Go Live" row text goes away; the checkbox shows it instead.

## Impact
- Affected specs: `streaming` (Live panel selection).
- Affected code: `apps/estream/ui/overlays.slint` (`LivePanel` rows and footer),
  `apps/estream/ui/types.slint` (`LiveRow` gains `included`), `apps/estream/ui/app.slint`
  (wiring), `apps/estream/src/app.rs` (`live-include` action, rows, starting several
  destinations: `details_only` becomes a list and `start_destination` handles several).
- Builds on `fix-live-panel-header` (Add platform and Manage… in the panel footer).
