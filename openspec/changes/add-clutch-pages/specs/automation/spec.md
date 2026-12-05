## ADDED Requirements

### Requirement: Stream Info Steps and Countdown Trigger
Macros SHALL have steps to set a shared stream info value, start or stop a countdown, and reload
a browser source. Triggers SHALL include Countdown finished, for a chosen countdown.

#### Scenario: Go live when the countdown ends
- **WHEN** a macro switches to the Live scene on Countdown finished for "start", and that countdown reaches zero
- **THEN** Clutch switches to Live once

#### Scenario: Hotkey starts a break timer
- **WHEN** a hotkey macro starts the "brb" countdown for 3 minutes
- **THEN** pages using "brb" show 03:00 counting down
