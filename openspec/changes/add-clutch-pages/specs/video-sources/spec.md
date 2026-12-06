## ADDED Requirements

### Requirement: Text Placeholders
A text source SHALL replace `{name}` with the variable of that name as text (a countdown as
mm:ss), `{uptime}` with the stream's running time (empty while offline) and `{time}` with the
clock. `{{` SHALL write a literal brace, and unknown names SHALL stay as typed. Text without
placeholders SHALL NOT redraw on a timer.

#### Scenario: Game in a lower third
- **WHEN** a text source reads "Playing {game}" and "game" is Apex
- **THEN** it shows "Playing Apex", and changes when "game" is applied

#### Scenario: Uptime offline
- **WHEN** a text source reads "{uptime}" and Clutch is not streaming
- **THEN** it shows nothing
