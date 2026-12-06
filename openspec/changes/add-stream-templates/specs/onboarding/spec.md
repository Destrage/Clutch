## ADDED Requirements

### Requirement: Template in First Run
For purposes that stream, first run SHALL offer a Template step showing the three templates with
a preview of each, plus "No template", which keeps today's plain scenes. The chosen template
SHALL be added for the canvas the user chose, and first run SHALL ask for the channel name and
topic it uses.

#### Scenario: Choose a template
- **WHEN** a new user picks Frost and types the channel name "Destrage"
- **THEN** the new setup has Frost's four scenes showing "Destrage", with the detected game capture and camera placed in the Live scene

#### Scenario: No template
- **WHEN** the user picks No template
- **THEN** the setup gets the plain Starting soon and Be right back scenes as before
