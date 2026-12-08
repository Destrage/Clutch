## ADDED Requirements
### Requirement: Quiet announcements for hidden YouTube streams
When "Skip unlisted and private YouTube" is on (the default), the go-live
announcement SHALL leave out YouTube broadcasts set to Unlisted or Private, and SHALL post
nothing when every streamed destination is such a broadcast or its vertical feed. Posting from
Share on request SHALL keep every link.

#### Scenario: Unlisted test stream
- **WHEN** the user goes live only to YouTube with the broadcast Unlisted
- **THEN** no webhook posts automatically

#### Scenario: Unlisted YouTube with Twitch
- **WHEN** the user goes live to Twitch and to a Private YouTube broadcast
- **THEN** the announcement has the Twitch link and no YouTube link

#### Scenario: Setting off
- **WHEN** the setting is off and the YouTube broadcast is Unlisted
- **THEN** the announcement goes out as before, with the YouTube link

#### Scenario: Post on request
- **WHEN** the user presses Post to Discord in Share during an Unlisted stream
- **THEN** the post includes the YouTube link
