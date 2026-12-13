## ADDED Requirements

### Requirement: MCP stream details
The MCP server SHALL offer tools to read and set the open setup's stream details for one platform
(YouTube, Twitch or Kick). Before going live, setting them SHALL save them as the Go live window's
Save does; while live, it SHALL update the platform as Edit details does and SHALL need the user's
permission to change outputs. Refused values SHALL return the plain reasons the window shows.

#### Scenario: Title set before going live
- **WHEN** an assistant calls `set_stream_details` for Twitch with a new title while offline
- **THEN** the open setup's Twitch title is saved and the next Go live uses it

#### Scenario: Refused YouTube title
- **WHEN** an assistant sets a YouTube title of 120 characters
- **THEN** nothing is saved and the tool says the title is 120 characters long and YouTube allows 100

### Requirement: MCP YouTube vertical canvas
When an MCP tool reads YouTube's stream details, the result SHALL say that the vertical canvas can
only be set in YouTube Studio and SHALL give the broadcast's Studio link.

#### Scenario: Vertical canvas asked for
- **WHEN** an assistant reads YouTube's details
- **THEN** the result says Vertical canvas is set in YouTube Studio only and includes the Studio link

### Requirement: MCP outputs
The MCP server SHALL offer tools to list destinations (enabled, platform, YouTube feed, canvas,
running) and to turn a destination on or off and change its canvas for the next Go live.

#### Scenario: Output canvas changed
- **WHEN** an assistant calls `set_output` to send the YouTube destination's Main canvas instead of Vertical
- **THEN** the Stream page shows Main for YouTube and the next Go live sends it

### Requirement: MCP what went live
The MCP server SHALL offer a tool that lists each running destination with its state, canvas and
output size, and for YouTube the broadcast id, watch link, and the privacy and latency YouTube
reports for the broadcast.

#### Scenario: What YouTube applied
- **WHEN** an assistant calls `get_live_outputs` while live on YouTube
- **THEN** the result has the broadcast's watch link and the latency and privacy read back from YouTube

### Requirement: MCP one output at a time
The MCP server SHALL offer tools to start, stop or restart one destination while the others keep
streaming. They SHALL need the user's permission to change outputs.

#### Scenario: Restart only YouTube
- **WHEN** an assistant calls `restart_output` for the YouTube destination while live on YouTube, Twitch and Kick, with outputs allowed
- **THEN** only YouTube reconnects and Twitch and Kick keep streaming

#### Scenario: Not allowed
- **WHEN** an assistant calls `stop_output` and changing outputs from MCP isn't allowed
- **THEN** nothing stops and the tool says where to allow it

### Requirement: MCP canvas picture
The MCP server SHALL offer a tool that returns a still image of a canvas's current frame, or of
the program, at most 1280 pixels on its long side, without changing anything on screen.

#### Scenario: Checking the vertical canvas
- **WHEN** an assistant calls `get_canvas_image` for the canvas "Vertical"
- **THEN** it gets a JPEG of that canvas's current picture, 720×1280 for a 1080×1920 canvas

### Requirement: MCP leaves audio as set
No MCP tool other than the mute and volume tools SHALL change a source's mute state or volume,
including tools that switch scenes or apply templates.

#### Scenario: Template applied while muted
- **WHEN** Desktop Audio is muted and an assistant applies a template
- **THEN** Desktop Audio is still muted afterwards
