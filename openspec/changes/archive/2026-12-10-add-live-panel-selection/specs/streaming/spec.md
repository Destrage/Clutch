## ADDED Requirements

### Requirement: Choosing destinations in the Live panel
The Live panel SHALL show, for each destination, a checkbox for whether Go Live includes it,
bound to the same setting as the switch in Settings → Stream and saved when changed. The panel
SHALL offer one button that starts all ticked destinations together: offline it SHALL do what Go
Live does for them, and while live it SHALL add the ticked destinations that are off to the
running stream through one Go live window, without restarting the destinations already live.

#### Scenario: Go live on a chosen set
- **WHEN** four destinations exist, the user ticks two of them in the Live panel and clicks
  "Go live on 2"
- **THEN** one Go live window covers those two platforms, and closing it starts both in one stream
  while the other two stay off

#### Scenario: The choice is the Go Live setting
- **WHEN** the user unticks a destination in the Live panel and later clicks Go Live
- **THEN** that destination is not started, and Settings → Stream shows it as not included

#### Scenario: Nothing ticked
- **WHEN** no destination is ticked and the user is offline
- **THEN** the panel's start button is disabled and reads "Pick destinations"

#### Scenario: Add several while live
- **WHEN** one destination is live and the user ticks two that are off and clicks
  "Start 2 selected"
- **THEN** both connect after one Go live window, and the destination already live is not
  interrupted

#### Scenario: Single destination still works
- **WHEN** the user clicks Start on one row
- **THEN** only that destination starts, whether or not it is ticked
