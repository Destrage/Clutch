## ADDED Requirements

### Requirement: Confirming the end of a recording
Stopping a recording from inside the app SHALL take two steps: a button SHALL stop it on a second
click 400 ms to 4 s after the first, and a hotkey or the palette on a second press within 3 s.
Macros and the remote API SHALL stop it at once.

#### Scenario: One click
- **WHEN** the user clicks Record once while recording
- **THEN** recording continues and the button reads "Click again to stop"

#### Scenario: Remote control
- **WHEN** an obs-websocket client sends StopRecord
- **THEN** the recording stops at once
