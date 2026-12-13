# onboarding Specification

## Purpose
The first run and going live: a setup chosen by purpose, optional setup parts, and a two-step Go Live box.

## Requirements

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

### Requirement: Two-Step Go Live
When the user clicks Go Live with no stream destination, the system SHALL ask only for the
platform and the stream key, and SHALL offer to sign in to the platform instead of pasting the
key. It SHALL fill in the server, encoder and bitrate automatically, and it SHALL recognise the
platform from the key's format. A button SHALL open the platform's page where the key is found.

#### Scenario: First stream to Twitch
- **WHEN** the user clicks Go Live, pastes a key starting with `live_` and clicks Go Live
- **THEN** Twitch is selected, the destination is saved with Twitch's server and a 6000 kb/s
  bitrate for 1080p60, and the stream starts

#### Scenario: Server pasted as the key
- **WHEN** the user pastes an `rtmp://` address into the key field
- **THEN** the box explains that this is the server address and asks for the key instead

#### Scenario: Signing in instead of pasting
- **WHEN** the user picks Twitch, clicks "Sign in with Twitch" and approves in the browser
- **THEN** the box shows who is signed in and the stream key is filled in from the account

#### Scenario: Account already connected
- **WHEN** the user picks a platform whose account is connected
- **THEN** the button reads "Use my <platform> account (name)" and fills in the key when clicked

### Requirement: Optional Setup Parts
The setup wizard SHALL list each optional part of the setup it will build with a checkbox:
webcam, game capture, microphone, desktop audio, chat overlay, alerts, and the "Starting soon"
and "Be right back" scenes. It SHALL leave out every unticked part. The defaults SHALL follow
the purpose: chat overlay, alerts and break scenes only for streaming games and talking to
camera; the webcam for every purpose but the basic setup. A user's choice SHALL survive a
purpose change.

#### Scenario: Streamer without a webcam on screen
- **WHEN** the user picks "Streaming games", unticks the webcam and clicks Get started
- **THEN** the setup has the screen, game, chat overlay and alerts, and no webcam source

#### Scenario: Break scenes
- **WHEN** the user picks "Talking to camera" and keeps the defaults
- **THEN** the setup also has "Starting soon" and "Be right back" scenes with large text, the
  chat overlay and alerts

#### Scenario: Camera purpose with the webcam unticked
- **WHEN** the user picks "Talking to camera" and unticks the webcam
- **THEN** the screen is used, and the list shows it

#### Scenario: Choice kept across purposes
- **WHEN** the user unticks the webcam, then picks another purpose
- **THEN** the webcam stays unticked

#### Scenario: Webcam added to the basic setup
- **WHEN** the user keeps Basic setup, ticks the webcam and clicks Get started
- **THEN** the "Main" scene has the screen with the webcam in a corner

### Requirement: Guided Tour
The system SHALL offer a guided tour that highlights, in order, scenes, sources, the preview, the
inspector, the sound mixer, recording and clips, setups, canvases, and Go Live. Each step SHALL
dim the rest of the studio and explain the highlighted part, with Back, Next, a step count and
Skip tour. A step whose part isn't on screen SHALL be skipped and not counted. Steps SHALL use
the user's own setup and canvas names. The tour SHALL not change the user's setup.

#### Scenario: Top level first
- **WHEN** a new user reaches the setups step, after the scenes, sources and sound steps
- **THEN** it highlights the setup pill, names the user's setup and explains that a setup holds everything for one kind of stream, such as one per game

#### Scenario: Single canvas
- **WHEN** the setup has a single canvas
- **THEN** the canvas step names it, explains how to add another, and the step count matches the steps shown

#### Scenario: Scenes first
- **WHEN** a new user starts the tour
- **THEN** the first step highlights the scenes and explains that scenes are layouts to switch between

### Requirement: Tour Keyboard and Screen Readers
The tour SHALL be usable with the keyboard alone, SHALL give its card screen-reader labels, and
SHALL follow the interface zoom and text size.

#### Scenario: Keyboard
- **WHEN** the tour is open and the user presses the Right arrow, Tab or Enter
- **THEN** Right goes to the next step, Tab moves between the card's buttons with a visible focus ring, and Enter presses the focused button

### Requirement: Skipping and Restarting the Tour
After a new user completes or skips the first-run wizard, the system SHALL offer to start the
tour or skip it. Finishing or skipping SHALL be remembered so the tour does not start on its
own again. Users updating from an earlier version SHALL not be offered it automatically. The
tour SHALL be available at any time from the command palette and Settings → About, and SHALL
close when streaming or recording starts.

#### Scenario: Skip
- **WHEN** a new user clicks "Skip, I know my way around"
- **THEN** the studio is shown without the tour, and the tour does not appear on later launches

#### Scenario: Restart later
- **WHEN** the user runs "Take the tour" from the command palette
- **THEN** the tour starts at the first step

#### Scenario: Going live during the tour
- **WHEN** a stream or recording starts while the tour is open
- **THEN** the tour closes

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

### Requirement: Check before going live
When the user starts a stream from the app and something is wrong, the system SHALL ask "Go live
anyway?" and list the problems in plain words: unavailable visible sources in the scenes going
live, no microphone in the setup, or every microphone muted. The user SHALL be able to go back
to fix them or go live anyway. With nothing wrong, the stream SHALL start without asking. The
remote API, macros and the MCP server SHALL start it without asking.

#### Scenario: Muted microphone
- **WHEN** the user clicks Go Live and every microphone is muted
- **THEN** the box says "Your microphone is muted", and Go live anyway starts the stream

#### Scenario: Waiting for a game
- **WHEN** the user clicks Go Live and the scene's visible Game capture is waiting for a game
- **THEN** the box names the Game capture with its reason, and Fix it closes the box without
  going live

#### Scenario: Nothing wrong
- **WHEN** the user clicks Go Live with every visible source available and a microphone on
- **THEN** the stream starts without the box

#### Scenario: Remote start
- **WHEN** an obs-websocket client starts the stream while the microphone is muted
- **THEN** the stream starts without the box
