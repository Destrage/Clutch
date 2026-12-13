## ADDED Requirements

### Requirement: Plain hints for technical settings
Technical stream and recording settings SHALL carry a hint that says in plain words what the
setting does and when to change it: the server, encoder, bitrate and audio track of a stream;
the rate control, keyframe interval and quality of a recording; and YouTube's latency,
auto-start, auto-stop and made-for-kids options. Icon-only top-bar buttons SHALL have tooltips
that say what they do, not only their name.

#### Scenario: Bitrate
- **WHEN** the user looks at a destination's Bitrate
- **THEN** the hint explains that higher looks sharper but needs a faster upload, and points to
  Optimize for this PC to pick one

#### Scenario: Replay buffer button
- **WHEN** the user hovers the replay buffer button
- **THEN** the tooltip says it keeps the last moments so they can be saved as a clip
