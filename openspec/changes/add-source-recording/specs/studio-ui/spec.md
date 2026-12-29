## ADDED Requirements

### Requirement: Source Recording Controls
A right-click on a source with a picture SHALL offer "Record this source" and "Record with every recording",
and the inspector SHALL offer both as well. A source being recorded SHALL be marked in the source list, with
its time in the inspector. Stopping it SHALL take two steps, like stopping a recording.

#### Scenario: From the source list
- **WHEN** the user right-clicks the webcam and picks Record this source
- **THEN** the recording starts and the webcam gets a red mark in the list

#### Scenario: Stopping
- **WHEN** the user clicks Stop on a source that is being recorded once
- **THEN** it keeps recording and the button asks for a second click

#### Scenario: Microphone
- **WHEN** the user right-clicks a source that only has sound
- **THEN** the menu doesn't offer to record it

### Requirement: Finding Source Recordings
Source recordings SHALL be saved in the recording folder under the recording's name with the source's name
added, and SHALL show under Recordings on the Clips page.

#### Scenario: Two files
- **WHEN** a recording with the source "Webcam" ends
- **THEN** both files are next to each other, and the second one's name ends in "(Webcam)"
