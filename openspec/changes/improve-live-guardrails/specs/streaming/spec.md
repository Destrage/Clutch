## ADDED Requirements

### Requirement: Confirming the end of a stream
Ending a stream from inside the app SHALL take two steps on every path: the Live deck, the top bar,
stopping the last running destination, a hotkey and the command palette. A button SHALL end the
stream on a second click 400 ms to 4 s after the first. A hotkey or the palette SHALL end it on a
second press within 3 s, with a message saying to press again. The remote API, macros and the MCP
server SHALL end the stream at once.

#### Scenario: One click in the top bar
- **WHEN** the user, live and editing the layout, clicks End stream in the top bar once
- **THEN** the stream continues and the button reads "Click again to end"

#### Scenario: Double-click by reflex
- **WHEN** the user clicks End stream twice within 400 ms
- **THEN** the stream continues

#### Scenario: Hotkey pressed by mistake
- **WHEN** the user presses the hotkey bound to stream.toggle once while live
- **THEN** the stream continues and a message says to press again to end it

#### Scenario: Remote control
- **WHEN** an obs-websocket client sends StopStream
- **THEN** the stream ends at once

### Requirement: Stream button names its action
While a stream exists, the top-bar stream button SHALL read "End stream" in every state
(connecting, live, reconnecting), and the stream's state SHALL be shown elsewhere.

#### Scenario: Reconnecting
- **WHEN** the stream is reconnecting
- **THEN** the top-bar button reads "End stream", not "Reconnecting…"
