# Change: Polish the studio controls

## Why
The UI audit that led to `improve-live-guardrails` and `move-settings-to-page` also found these
problems. They slow setup and live adjustments, or hide state, and none of them is covered by
those two changes:

- Scene buttons on the Live deck share one row at equal widths. Past about six scenes their names
  are cut to a few letters, and scenes after the ninth have no key.
- The deck labels scenes F1 to F9, but those keys only work while Clutch is in front, which is
  rarely true while the creator is in a game. Nothing says so.
- The top bar repeats Clips, Automation and Settings from the sidebar, and puts the theme toggle
  next to Record. Because of that, labels collapse to icons below 1380 px, so most 1080p side
  monitors at 125% scaling lose them.
- When a source goes missing mid-stream (a game capture loses its window, a camera is
  unplugged), the deck shows a 10 px amber dot on a knob at most. The layers panel's
  "Unavailable" badge is hidden while live, and the mixer shows a bare "●".
- Level meters have no dB scale, mixer faders are 12 px tall, and nothing stays lit after a peak
  clips.
- Record stops on one click, which splits a recording meant to be one file.
- "AI assistant connected" is in the accent colour, while a healthy stream's status is muted, so
  the assistant notice stands out more than the stream.
- The status bar spends room on render time and the GPU name, which matter only when
  troubleshooting.
- "Clip that" stays an enabled primary button when the clip buffer is off. Pressing it gives an
  error toast, not a clip.
- Buttons and icon buttons can't be reached with Tab and have no focus ring. Only text fields take
  keyboard focus, though project.md requires full keyboard navigation.
- Status dots outside the deck (destinations panel, status bar, mixer) are 7–8 px and use colour
  alone.

## What Changes
- **Scene buttons that scale:** deck scene buttons keep a minimum width, wrap to a second row
  when they don't fit, and scroll past two rows. Scenes 10 to 18 get Shift+F1 to Shift+F9.
- **Honest scene keys:** the key badges say they work while Clutch is in front (tooltip, and a
  small "in Clutch" note on the row). "Set game hotkeys…" opens Automation with one macro per
  scene, each with a hotkey trigger and a Switch scene step, ready for the user to pick keys
  that work in games. A scene with a global hotkey shows that key on its button.
- **A calmer top bar:** Clips, Automation and Settings leave the top bar (they stay in the
  sidebar, the palette and their shortcuts). The theme toggle moves to Settings → Appearance and
  the palette, where Theme: Dark / Light / Follow system already exist. The compact threshold
  drops to match the shorter row.
- **Missing sources show up while live:** when a visible source in the program scene becomes
  unavailable, a health alert names it and the deck shows a warning with the source's name. A
  click opens Edit layout with it selected, where its settings show the problem. The mixer's
  "●" becomes a warning icon with the reason in a tooltip.
- **Readable meters and faders:** meters get faint ticks at -40, -20, -10 and -3 dB. Faders keep
  a thin track but get a 20 px hit area. A clip marker lights when a peak reaches 0 dB and stays
  lit until clicked.
- **Stopping a recording needs confirming:** Record's stop takes the same two steps as ending a
  stream (from `improve-live-guardrails`) on the deck, the top bar, hotkeys and the palette.
  Macros and the remote API stop at once.
- **Status bar priorities:** the AI assistant notice uses faint text. Render time and the GPU
  name move into the fps tooltip and Stats. Stream health and fps stay.
- **Clip button matches the buffer:** while the clip buffer is off, the deck's clip button reads
  "Start clip buffer" and starts it.
- **Keyboard focus everywhere:** `Button`, `IconButton`, toggles and segmented controls take Tab
  focus in reading order, show a 2 px accent focus ring, and act on Enter or Space.
- **Larger status marks everywhere:** the state marks from `improve-live-guardrails` (10 px, a
  shape per state) replace the remaining colour-only dots in the destinations panel, status bar
  and mixer.

## Impact
- Affected specs: studio-ui, stats-health, recording.
- Affected code: `apps/estream/ui/deck.slint`, `apps/estream/ui/panels.slint` (TopBar,
  LevelMeter, MixerRow, StatusBar), `apps/estream/ui/widgets.slint` (Button, IconButton, Toggle,
  Segmented, Slider), `apps/estream/ui/overlays.slint` (LivePanel), `apps/estream/ui/app.slint`
  (deck keys), `apps/estream/src/app.rs` (missing-source alert, record confirmation, scene macro
  creation), `apps/estream/src/actions.rs`.
- Depends on `improve-live-guardrails` for the two-step confirmation and the state marks. Build
  it after that change.
- Removing the top-bar buttons changes where some users click. Every action stays in the sidebar
  and the palette, and keeps its shortcut.
