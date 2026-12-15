## MODIFIED Requirements

### Requirement: Global Hotkeys
Hotkey triggers SHALL work while another application is focused. A hotkey that another program
has already registered SHALL be reported to the user rather than silently ignored. On Windows,
the middle, back and forward mouse buttons SHALL be usable as hotkeys and push to talk keys,
alone or with modifiers.

#### Scenario: Hotkey while gaming
- **WHEN** the user presses Ctrl+F9 bound to "switch to BRB" while a game is focused
- **THEN** the program switches to "BRB"

#### Scenario: Mouse side button
- **WHEN** the user clicks "Set key" for push to talk and presses the mouse's back button
- **THEN** the key is set to "Mouse4", and holding that button while a game is focused opens
  the microphone
