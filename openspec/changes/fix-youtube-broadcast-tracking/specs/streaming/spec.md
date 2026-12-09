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
