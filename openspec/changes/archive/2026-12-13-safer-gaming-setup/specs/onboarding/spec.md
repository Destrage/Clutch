## MODIFIED Requirements

### Requirement: Purpose-Based First Run
On first run the system SHALL ask what the user wants to do: a basic setup, stream games, talk
to camera, record videos, or make vertical video. Basic setup SHALL be listed first and SHALL be
selected when the wizard opens. The system SHALL create a ready-to-use scene for that purpose
from the detected devices: primary screen, game capture, webcam, desktop audio, and the default
microphone with noise suppression enabled. Before creating it, it SHALL show what it found.

#### Scenario: Gamer with a webcam
- **WHEN** a new user picks "Streaming games" on a PC with a webcam
- **THEN** the scene has the screen and, on Windows, a game capture that shows the game when one
  is fullscreen or borderless; it places the webcam in a corner, and has desktop audio and a
  noise-suppressed microphone

#### Scenario: No webcam
- **WHEN** a new user picks "Talking to camera" and no webcam is connected
- **THEN** the screen is used instead, and the wizard says no webcam was found

#### Scenario: Basic setup by default
- **WHEN** a new user opens the wizard and clicks Get started without changing anything
- **THEN** one scene named "Main" is created at 1080p 30 fps with the primary screen, a
  noise-suppressed microphone and desktop audio, and nothing else

## ADDED Requirements

### Requirement: Gaming Setup Keeps Private Things Off Stream
When the wizard builds a "Streaming games" setup on Windows with the game capture included, the
game capture SHALL carry the game's sound, desktop audio SHALL start muted, and the screen
capture SHALL start hidden. The wizard SHALL say that desktop audio is muted because it would also
send voice chat and other apps. Without the game capture, nothing here applies.

#### Scenario: Defaults on Windows
- **WHEN** a new user on Windows picks "Streaming games" and keeps the defaults
- **THEN** the game capture's sound is on, the screen capture is hidden, and desktop audio is muted

#### Scenario: Wizard explains the muted desktop audio
- **WHEN** a new user on Windows picks "Streaming games"
- **THEN** the wizard lists the game "and its sound, whenever one is fullscreen or borderless" and
  lists desktop audio as muted because it would also send Discord and other apps

#### Scenario: Game unticked or another platform
- **WHEN** a new user picks "Streaming games" on Linux or macOS, or unticks the game on Windows
- **THEN** the screen capture is visible and desktop audio is on
