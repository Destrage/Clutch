## ADDED Requirements

### Requirement: Stream Kit in First Run
For purposes that stream, first run SHALL offer a Stream kit step showing the three kits with a
preview of each, plus "No kit", which keeps today's plain break scenes. The chosen kit SHALL be
added for the canvas the user chose.

#### Scenario: Choose a kit
- **WHEN** a new user picks Frost in first run
- **THEN** the new setup has Frost's four scenes with the detected game capture and camera placed in the Live scene

#### Scenario: No kit
- **WHEN** the user picks No kit
- **THEN** the setup gets the plain Starting soon and Be right back scenes as before
