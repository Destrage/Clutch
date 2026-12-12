# Design: improve-live-guardrails

## Where the end confirmation lives
Today `toggle_stream()` ends the stream directly and only the deck's End stream button
keeps its own two-click state in Slint. The confirmation moves to Rust so every in-app path
shares it:

- `request_end_stream(origin)` with `origin` = `Button` | `Key` (hotkey or palette).
  - First call: remember `(origin, Instant)` and return. Buttons switch to "Click again to end"
    through a window property (`end-armed: bool`). Keys show a toast: "Press again to end the
    stream".
  - Second call: ends the stream if it's 400 ms to 4 s after the first (buttons) or under 3 s
    (keys). A second click under 400 ms is ignored, and the armed state stays.
  - The arm clears after its window, when the stream ends some other way, or when the state
    changes to off.
- Remote API, macros and MCP keep calling the existing direct stop. They are deliberate, and
  obs-websocket StopStream must act at once.
- `go_live_clicked()` while a stream exists calls `request_end_stream(Button)`. The `stream.toggle`
  action from a hotkey or the palette calls `request_end_stream(Key)`. Starting is unchanged.
- The destinations panel's per-row Stop asks for confirmation only when it would stop the last
  running destination, because that ends the stream for viewers.

## On-air state
The deck already receives `stream-state` (0 off, 1 connecting, 2 live, 3 reconnecting) through
`deck-visible`. The badge becomes a small component with:

| state | text | fill | mark |
|---|---|---|---|
| 1 | CONNECTING | amber | pulsing ring |
| 2 | LIVE · time | red (`Theme.live`) | filled dot |
| 3 | RECONNECTING · attempt N | amber | turning arrows |

The attempt number comes from the worst destination's `network.attempt`, added to the window as
`stream-attempt`. The top bar gets the same badge as a separate element left of the stream
button, so the button's label is always the action.

## Health readout
`stream-info` already holds a per-platform summary. A new `stream-worst` string ("Twitch · 4.2%
dropped", or "" when healthy) comes from the same loop that builds `LiveRow`s in `app.rs`, which
picks the destination with the highest health level, then the highest dropped percentage. The
deck shows:
- next to the badge: total kb/s and total dropped %, in `text` colour (not muted);
- at health 2 or 3: a filled pill with `triangle-alert` and `stream-worst`.

## State shapes
One `StateMark` widget (8–10 px) draws the mark for a `LiveRow.state`: filled circle (2), ring
(1), arrows (3), triangle (4), hollow circle (0). Used by `PlatformChip`, the deck's destination
rows, LivePanel rows and the status bar's stream dot. Chips add the state word for states other
than 2.

## Microphone pill
"Microphones" = mixer strips whose kind is `audio_input` and which are heard in the program mix.
- No microphone: the pill is hidden.
- All muted: MIC MUTED (red fill, `mic-off` icon). None muted: MIC ON (neutral, `mic` icon).
  Some muted: "1 of 2 mics muted" (amber).
- Click (and `audio.mics.toggle`): if any microphone is on, mute every microphone. Otherwise unmute
  every microphone. It's sent as the existing mute commands grouped into one undo step.
- The pill shows the hotkey bound to `audio.mics.toggle`, if any, read from the hotkey bindings.

## Knob wheel on the deck
`SoundKnob` gets `wheel-needs-ctrl: bool`. The deck sets it, and the Stage does not. Without Ctrl
the wheel event is rejected so it does nothing.

## Compact deck top bar
`compact` is computed like the TopBar's: from `window-width` against an estimate of the full
row's width (fixed parts plus about 120 px per platform chip). In compact mode: icon buttons with
tooltips for Share, Studio mode and Edit layout, and one chip "3 platforms" with the worst state's
mark that opens the destinations panel. The badge, mic pill and End stream keep their full size.
