## MODIFIED Requirements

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

## ADDED Requirements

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
