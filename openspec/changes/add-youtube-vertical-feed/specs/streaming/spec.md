## ADDED Requirements

### Requirement: YouTube vertical feed
A YouTube destination SHALL have a Feed: Horizontal (the default) or Vertical. A Horizontal feed
SHALL behave as a YouTube destination always has. A Vertical feed SHALL only send video to its
stream key: it SHALL NOT have a Go live section, create, update, bind or delete a broadcast, have
its key switched to a broadcast's stream, or add a chat, viewer count, share link or YouTube status
check. Get stream key on a Vertical feed SHALL fill the key of the channel's stream whose title
contains "vertical", preferring one no broadcast is bound to, and SHALL say to choose Vertical
canvas → Encoder in YouTube Studio when there is none. Settings → Stream SHALL offer Add vertical
feed on a Horizontal YouTube destination.

#### Scenario: Dual-format stream
- **WHEN** the user has a YouTube destination on the 16:9 canvas and a vertical feed on the 9:16
  canvas, YouTube Studio's Stream page uses Encoder for the vertical canvas, and the user clicks
  Go Live
- **THEN** the Go live window shows one YouTube section, both feeds connect, YouTube shows one
  broadcast with both formats, and the chat tab shows the YouTube chat once

#### Scenario: Adding the vertical feed
- **WHEN** the user clicks Add vertical feed on the YouTube destination with YouTube connected and
  a 9:16 canvas
- **THEN** a destination "YouTube Vertical" is added with Feed Vertical on the 9:16 canvas and the
  same encoder settings, and its stream key is filled from the channel's "Vertical stream key"

#### Scenario: No vertical stream key yet
- **WHEN** the user clicks Get stream key on a vertical feed and the channel has no stream whose
  title contains "vertical"
- **THEN** the key is left as it is and Clutch says to choose Vertical canvas → Encoder on YouTube
  Studio's Stream page first

#### Scenario: Existing settings
- **WHEN** a user with a YouTube destination starts this version for the first time
- **THEN** the destination's Feed is Horizontal and streaming to YouTube works as before
