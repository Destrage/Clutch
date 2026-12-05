## ADDED Requirements

### Requirement: Text Placeholders
A text source SHALL replace `{key}` with the setup's shared value of that name,
`{countdown:key}` with the countdown's remaining time as mm:ss, `{uptime}` with the stream's
running time (empty while offline) and `{time}` with the clock. `{{` SHALL write a literal brace.
Text without placeholders SHALL NOT redraw on a timer.

#### Scenario: Game in a lower third
- **WHEN** a text source reads "Playing {game}" and "game" is Apex
- **THEN** it shows "Playing Apex", and changes when "game" changes

#### Scenario: Uptime offline
- **WHEN** a text source reads "{uptime}" and Clutch is not streaming
- **THEN** it shows nothing
