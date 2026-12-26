## ADDED Requirements

### Requirement: Live Alert Sounds
While live, the system SHALL play a sound on the monitoring device when a destination that was live
loses its connection, when it is live again, and when it stops because of an error. Each SHALL have
a switch, on by default. The sounds SHALL NOT be added to the stream or recordings, and the settings
SHALL say so when a Desktop Audio source captures the monitoring device and would pick them up.

#### Scenario: Connection lost and back
- **WHEN** a live destination loses its connection and reconnects
- **THEN** the "lost" sound plays once, then the "back" sound

#### Scenario: Several destinations drop together
- **WHEN** three destinations lose their connection at the same moment
- **THEN** one "lost" sound plays

#### Scenario: Ending the stream
- **WHEN** the user ends the stream
- **THEN** no alert sound plays

### Requirement: Muted Microphone Sound
The system SHALL offer a sound, off by default, that plays once when every microphone has been muted
for 30 seconds while live. Unmuting SHALL reset it, and push to talk SHALL NOT count as muted.

#### Scenario: Forgotten mute
- **WHEN** the sound is on and the only microphone stays muted for 30 seconds while live
- **THEN** the sound plays once and not again until the microphone was unmuted

#### Scenario: Short mute
- **WHEN** the user mutes for 10 seconds
- **THEN** no sound plays
