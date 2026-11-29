# remote-api Specification

## Purpose
Remote control over the obs-websocket v5 protocol, so Stream Deck, Touch Portal and similar tools can drive Clutch: requests, events and settings.

## Requirements

### Requirement: obs-websocket v5 Compatible Server
The system SHALL provide an optional WebSocket server that implements obs-websocket protocol
v5 (RPC version 1). This covers the Hello/Identify handshake, password authentication, event
subscriptions, requests, request batches, and the JSON and MessagePack encodings, so that
existing obs-websocket clients can control eStream without modification.

#### Scenario: Authenticated connection
- **WHEN** the server has a password and a client answers the Hello challenge correctly
- **THEN** the client receives Identified with negotiated RPC version 1

#### Scenario: Wrong password
- **WHEN** a client identifies with a wrong authentication string
- **THEN** the connection closes with code 4009

#### Scenario: Request before identification
- **WHEN** a client sends a Request before Identify
- **THEN** the connection closes with code 4007

### Requirement: Remote Requests
The server SHALL support the requests commonly used by controllers: scenes, program and
preview, studio mode, inputs (including mute and volume), transitions, scene items, stream,
record, replay buffer, media inputs and filter enable state. It SHALL return OBS request status
codes. Every change SHALL go through the command bus, so it appears in the studio and can be
undone.

#### Scenario: Switch scene remotely
- **WHEN** a client sends `SetCurrentProgramScene` with an existing scene name
- **THEN** that scene goes on program using the current transition, and the studio shows it

#### Scenario: Unknown scene
- **WHEN** a client sends `SetCurrentProgramScene` with a name that doesn't exist
- **THEN** the response has `result: false` and code 600 (ResourceNotFound)

#### Scenario: Mute from a controller
- **WHEN** a client sends `ToggleInputMute` for the microphone
- **THEN** the microphone is muted in the mixer, and Undo unmutes it

### Requirement: Remote Events
The server SHALL send events to the clients subscribed to them. The events cover changes made
anywhere (the UI, undo, other clients): scenes, inputs, scene items, transitions, filters,
outputs and studio mode. Volume meters SHALL be sent only to clients that subscribe to the
high-volume `InputVolumeMeters` event.

#### Scenario: UI change reaches the controller
- **WHEN** the user switches scene in the studio
- **THEN** subscribed clients receive `CurrentProgramSceneChanged` with the new scene name

### Requirement: Remote Control Settings
Remote control SHALL be off by default and configurable in Settings: enabled, port (default
4455) and password. The password SHALL be stored encrypted. Settings SHALL show the address
clients connect to and how many are connected.

#### Scenario: Port in use
- **WHEN** the server is enabled on a port another program already uses
- **THEN** Settings shows that the port is unavailable, and the rest of the studio keeps working

### Requirement: MCP Server
The system SHALL provide an optional Model Context Protocol server, off by default, reachable
only from the local machine over Streamable HTTP and protected by a bearer token. The system
SHALL also offer a stdio bridge mode that relays to the running app. Settings SHALL offer a way
to copy the connection details.

#### Scenario: Assistant connects
- **WHEN** MCP is enabled and a client connects to the local endpoint with the right token
- **THEN** the client can list Clutch's tools and the status bar shows that an AI assistant is connected

#### Scenario: Wrong or missing token
- **WHEN** a client connects without the token or with a wrong one
- **THEN** the request is rejected with HTTP 401 and no tool runs

#### Scenario: Stdio bridge without the app
- **WHEN** `clutch --mcp-stdio` starts while Clutch is not running or MCP is off
- **THEN** it exits with an error that says to open Clutch and enable AI assistants

### Requirement: MCP Tools
The MCP server SHALL offer tools to read status, setups, canvases, scenes, sources, stats and
health alerts, and to switch scenes, show or hide sources, set text, set volume and mute, save
a replay clip, add a marker, and start or stop recording and streaming. Every tool that changes
state SHALL go through the command bus, as the same action does in the UI.

#### Scenario: Switch scene
- **WHEN** an assistant calls `switch_scene` with the name "BRB"
- **THEN** the program scene switches to BRB and remote clients receive the same scene-changed event as for a UI switch

#### Scenario: Unknown scene
- **WHEN** an assistant calls `switch_scene` with a name that doesn't exist
- **THEN** the tool returns an error listing the scene names that do exist

### Requirement: MCP Safety
Starting or stopping a stream and stopping a recording through MCP SHALL be refused unless
the user has allowed it in Settings (off by default). No MCP tool SHALL return stream keys,
account tokens or passwords. Every MCP action SHALL be logged with the client's name.

#### Scenario: Going live not allowed
- **WHEN** an assistant calls `start_streaming` and going live from MCP is not allowed
- **THEN** nothing starts and the tool returns an error saying where to allow it

#### Scenario: Secrets stay hidden
- **WHEN** an assistant reads status, stats or any list
- **THEN** no stream key, token or password appears in the result
