## ADDED Requirements

### Requirement: Scene buttons that scale
Scene buttons on the Live deck SHALL keep a minimum width, wrap to more rows when they don't fit,
and scroll past two rows. Scenes 10 to 18 SHALL have Shift+F1 to Shift+F9.

#### Scenario: Twelve scenes
- **WHEN** a setup has 12 scenes and the deck is 1280 px wide
- **THEN** every scene button shows a readable name, and the 11th scene is labelled ⇧F2

### Requirement: Scene keys that say where they work
The Live deck SHALL say that its scene keys work while Clutch is in front, and SHALL offer to set
game hotkeys. That SHALL create a macro per scene with a hotkey trigger and a Switch scene step,
and open Automation. A scene button SHALL show the scene's global hotkey when a macro binds one.

#### Scenario: Setting game hotkeys
- **WHEN** the user clicks Set game hotkeys… on the deck
- **THEN** Automation opens with a "Switch to <scene>" macro for each scene, ready for a key

#### Scenario: A bound key
- **WHEN** the macro "Switch to Live" has the hotkey Ctrl+Alt+1
- **THEN** the Live scene button on the deck shows Ctrl+Alt+1

### Requirement: Missing sources on the Live deck
When a visible item in the program scene becomes unavailable while live, the Live deck SHALL show
a warning that names it, and clicking the warning SHALL open Edit layout with that item
selected, so its settings and the problem are shown.
Mixer rows SHALL show a source's problem as a warning icon with the reason in its tooltip.

#### Scenario: Camera unplugged
- **WHEN** the webcam is unplugged during a stream
- **THEN** the deck shows "Webcam unavailable", and clicking it opens Edit layout with the webcam
  selected

### Requirement: Readable meters and faders
Level meters SHALL show ticks at -40, -20, -10 and -3 dB and a clip marker that lights when a peak
reaches 0 dB and stays lit until clicked. Mixer faders SHALL accept pointer input across a 20 px
tall area.

#### Scenario: Clipping
- **WHEN** the microphone peaks at 0 dB once
- **THEN** its CLIP marker stays lit until the user clicks it

### Requirement: Clip button matches the clip buffer
While the clip buffer is off, the Live deck's clip button SHALL read "Start clip buffer" and start
the buffer when clicked.

#### Scenario: Buffer off
- **WHEN** the clip buffer is off and the user clicks the deck's clip button
- **THEN** the clip buffer starts and the button changes to Clip that

### Requirement: Top bar without duplicates
The top bar SHALL NOT repeat sections the sidebar has (Clips, Automation, Settings) and SHALL NOT
hold the theme toggle. Those actions SHALL stay in the sidebar, Settings and the command palette,
with their shortcuts.

#### Scenario: Opening Settings
- **WHEN** the user wants Settings while the top bar has no gear
- **THEN** the sidebar's Settings, Ctrl+, and the palette each open it

### Requirement: Status bar priorities
The status bar SHALL show fps, health and stream status ahead of troubleshooting details. Render
time and the GPU name SHALL be in the fps tooltip and Stats, and the AI assistant notice SHALL use
faint text.

#### Scenario: Hovering fps
- **WHEN** the user hovers the fps readout
- **THEN** a tooltip shows the render time and the GPU

### Requirement: Keyboard focus on every control
Buttons, icon buttons, switches and segmented controls SHALL take focus with Tab in reading order,
show a visible focus ring while focused from the keyboard, and act on Enter or Space.

#### Scenario: Keyboard only
- **WHEN** the user presses Tab until Record is focused and presses Enter
- **THEN** a focus ring marks Record and recording starts

#### Scenario: Pointer click
- **WHEN** the user clicks a button with the mouse
- **THEN** no focus ring is drawn

### Requirement: Status marks beyond the deck
The destinations panel, the status bar and mixer rows SHALL mark states with the same shapes as
the Live deck, at least 10 px, not colour alone.

#### Scenario: Destinations panel
- **WHEN** a destination is reconnecting
- **THEN** its row in the destinations panel shows the reconnecting mark, not only an amber dot
