## ADDED Requirements

### Requirement: Variable Steps and Triggers
Macros SHALL have steps to set a variable, start or stop a countdown, and reload a browser
source. Triggers SHALL include Countdown ends, for a chosen countdown, and Variable changes,
for a chosen variable.

#### Scenario: Go live when the countdown ends
- **WHEN** a macro switches to the Live scene on Countdown ends for "start", and that countdown reaches zero
- **THEN** Clutch switches to Live once

#### Scenario: Hotkey starts a break timer
- **WHEN** a hotkey macro starts the "brb" countdown for 3 minutes
- **THEN** sources bound to "brb" show 03:00 counting down
