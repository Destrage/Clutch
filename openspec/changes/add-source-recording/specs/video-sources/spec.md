## ADDED Requirements

### Requirement: Avatars in Source Recordings
Recording a camera with an avatar SHALL record what the camera source shows and never the uncovered camera
picture. Turning the avatar off while that camera is recorded SHALL ask first, also when nothing else is
recording or streaming.

#### Scenario: Camera with an avatar
- **WHEN** the user records a camera in Avatar only mode
- **THEN** the file shows the character on the chosen background color and no part of the room or face

#### Scenario: Turning it off
- **WHEN** only that camera is being recorded and the user sets Avatar to Off
- **THEN** the studio asks first, and the avatar stays on unless the user confirms
