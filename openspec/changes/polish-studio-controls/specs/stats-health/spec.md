## ADDED Requirements

### Requirement: Unavailable source alerts
Stats and health SHALL raise an alert for each visible item in the program scene whose source is
unavailable, naming the source and giving its reason. Hidden items SHALL NOT raise it.

#### Scenario: Game capture lost
- **WHEN** a visible game capture in the program scene loses its game window
- **THEN** an alert names the game capture with its reason, and the status bar shows a warning

#### Scenario: Hidden item
- **WHEN** a hidden item's source is unavailable
- **THEN** no alert is raised for it
