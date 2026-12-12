# Tasks: improve-live-guardrails

## 1. Ending a stream
- [x] 1.1 `request_end_stream(origin)` in `app.rs` with the button and key windows; `end-armed`
      window property; toast for keys
- [x] 1.2 Route `go_live_clicked()` (while live), the `stream.toggle` action, the deck's End
      stream and the destinations panel's last-destination Stop through it; remote API, macros
      and MCP keep the direct stop
- [x] 1.3 Top-bar stream button reads "End stream" whenever a stream exists
- [x] 1.4 Unit tests: second click under 400 ms ignored; second click in the window ends; arm
      expires; key needs a second press; remote stop is immediate

## 2. On-air state
- [x] 2.1 Badge component for connecting / live / reconnecting with attempt number
      (`stream-attempt`), on the deck and as a pill in the top bar
- [x] 2.2 `StateMark` widget; use it in PlatformChip, deck destination rows, LivePanel rows and
      the status bar; state word on chips for states other than live

## 3. Health
- [x] 3.1 `stream-worst` and totals from the LiveRow loop; test the worst-destination pick
- [x] 3.2 Deck readout next to the badge; filled warning pill at health 2 and 3; both open Stats

## 4. Microphones
- [x] 4.1 `audio.mics.toggle` action (bindable, in the palette); one undo step for the group
- [x] 4.2 Mic pill on the deck: hidden, on, muted, partly muted; shows the bound hotkey
- [x] 4.3 Tests: toggle mutes all when any is on, unmutes all when all are muted

## 5. Mistakes on the mixer and knobs
- [x] 5.1 `wheel-needs-ctrl` on SoundKnob, set on the deck
- [x] 5.2 Move Remove from MixerRow into its right-click and ⋯ menu

## 6. Narrow windows
- [x] 6.1 Compact deck top bar (icon buttons, summary chip); badge, mic pill and End stream keep
      their size

## 7. Check
- [x] 7.1 Build, clippy, tests; `openspec validate improve-live-guardrails --strict`
- [x] 7.2 In-app check against a local RTMP target: connecting, live, a forced reconnect, ending
      from each path, the mic pill, and the deck at 1000 px wide with three destinations
      (checked with a local SRT receiver: one destination live, the rest reconnecting; the
      hotkey and palette paths are covered by unit tests, not driven in the app)
