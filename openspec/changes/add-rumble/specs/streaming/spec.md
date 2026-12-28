## ADDED Requirements
### Requirement: Rumble destination
Clutch SHALL offer Rumble as a streaming platform with its recommended bitrates, and SHALL let the
user save a static stream server and key that is reused for every stream.

#### Scenario: Going live without Rumble Studio
- **WHEN** the saved static key has a live stream template on Rumble and the user goes live in Clutch
- **THEN** Clutch connects with the saved key and Rumble creates the stream from the template

#### Scenario: Existing custom destination
- **WHEN** a custom destination already uses a Rumble server
- **THEN** Clutch offers to make it a Rumble destination and keeps its server and key

### Requirement: Connecting Rumble
Clutch SHALL connect a Rumble channel with the user's Live Stream API link, SHALL store the link
encrypted, SHALL NOT write it to logs, and SHALL NOT ask for a Rumble password.

#### Scenario: Working link
- **WHEN** the user pastes a valid Live Stream API link
- **THEN** Clutch checks it and shows Rumble as connected

#### Scenario: Wrong link
- **WHEN** the link isn't a Rumble link or Rumble refuses it
- **THEN** Clutch says so and doesn't save it

#### Scenario: Streaming without the link
- **WHEN** only the stream key is saved
- **THEN** streaming works, and chat and viewers say that the link is needed

### Requirement: Rumble stream check
With Rumble connected, Clutch SHALL warn when Rumble reports no live stream one minute after Clutch
started sending to it.

#### Scenario: No template on the key
- **WHEN** Clutch has been sending to Rumble for a minute and Rumble reports no live stream
- **THEN** Clutch says that viewers may not see the stream and points to the static key's template

### Requirement: Ending a Rumble stream
When a stream to Rumble ends, Clutch SHALL say that going live again soon continues the same stream
on Rumble, and SHALL offer to open the Rumble page where it can be ended.

#### Scenario: Finished streaming
- **WHEN** the user ends a stream that was sending to Rumble
- **THEN** Clutch says to end it on Rumble too if they are done, with a button that opens Rumble's live streams
