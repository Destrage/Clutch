## ADDED Requirements

### Requirement: Following the live YouTube broadcast
When YouTube goes live on a broadcast other than the one Clutch created for the stream, Clutch
SHALL delete its own broadcast if YouTube says it never went live, and SHALL use the live
broadcast's watch link for Share and the go-live announcement.

#### Scenario: YouTube Studio's broadcast wins
- **WHEN** the Go live window created a broadcast and YouTube starts YouTube Studio's own broadcast
  on the same stream key instead
- **THEN** Clutch deletes the broadcast it created, the share link and the Discord announcement
  point at the live broadcast, and one message says so

#### Scenario: Clutch's broadcast goes live
- **WHEN** the broadcast Clutch created goes live
- **THEN** it is kept, and the share link points at it

### Requirement: Vertical canvas reminder
When the stream includes a YouTube vertical feed, the Go live window's YouTube section SHALL show
one short line saying to set Vertical canvas to Encoder in YouTube Studio, with a button that
opens the chosen broadcast in YouTube Studio (or the Stream page for a new broadcast), and for a
new broadcast a Refresh button that loads the broadcasts again.

#### Scenario: New broadcast with a vertical feed
- **WHEN** the user opens Go live with a vertical feed and no broadcast waits on the key
- **THEN** the YouTube section says to set Vertical canvas to Encoder on YouTube Studio's Stream
  page and click Refresh, and Refresh chooses the broadcast Studio made on the key

#### Scenario: No vertical feed
- **WHEN** the user goes live without a vertical feed
- **THEN** the YouTube section shows no vertical canvas line

### Requirement: YouTube latency is Clutch's setting
The YouTube latency in the Go live window SHALL be the setup's, else the last one used, else Normal.
It SHALL NOT be copied from a broadcast waiting on the key or from the channel's last broadcast.

#### Scenario: Studio set Ultra-low
- **WHEN** YouTube Studio made a broadcast on the key with Ultra-low latency and the setup uses
  Normal
- **THEN** the window chooses that broadcast with Normal latency, and Clutch applies Normal to it

## MODIFIED Requirements

### Requirement: Stream details per setup
Each setup SHALL keep its own go-live details for each destination. Going live and Save SHALL
store the details in the open setup. The Go live window SHALL pre-fill each section from the open
setup's details, and only without them from the channel's current details or the destination's
last details. Hotkey, macro and remote starts SHALL use the open setup's details.

#### Scenario: Switching games
- **WHEN** the user went live with the Apex setup titled "Apex with friends" in category Apex
  Legends, switches to the PUBG setup that was saved with "PUBG squads" in category PUBG, and
  clicks Go Live
- **THEN** the window shows "PUBG squads" and PUBG on Twitch and Kick, and PUBG's YouTube title and
  description

#### Scenario: Switching back
- **WHEN** the user then switches back to the Apex setup and clicks Go Live
- **THEN** the window shows "Apex with friends" and Apex Legends again, although the channels still
  show PUBG

#### Scenario: Setup without details
- **WHEN** the user opens a new setup that has never been saved or streamed with
- **THEN** the window pre-fills from the channel's current details, else the destination's last
  details, as before, with Normal latency

#### Scenario: Hotkey start
- **WHEN** the user starts the stream with a hotkey in the PUBG setup
- **THEN** Clutch applies the PUBG setup's details on every connected platform before the video
  starts

#### Scenario: Existing details carried over
- **WHEN** a user with remembered details starts this version for the first time
- **THEN** the Go live window fills in as before, and going live keeps the details in the open
  setup

#### Scenario: Broadcast waiting on YouTube
- **WHEN** the PUBG setup has its own YouTube details with Normal latency and YouTube Studio has a
  broadcast waiting on the key, copied from the last Apex stream with Ultra-low latency
- **THEN** the window chooses that broadcast with the PUBG setup's title, description, privacy,
  category and Normal latency, and keeps the broadcast's auto-start
