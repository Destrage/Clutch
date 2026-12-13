## ADDED Requirements

### Requirement: Channel variables
The system SHALL keep read-only channel variables up to date from the connected accounts: viewers
per platform and in total, followers and subscribers where the platform gives them, the YouTube
live's likes, the latest follower, subscriber, gifter, cheer, raider and Super Chat, and this
stream's counts of follows, subs, gifts, bits and raids. They SHALL be usable wherever variables
are, and setting one SHALL be refused.

#### Scenario: Latest follower on screen
- **WHEN** a text source shows `{latest.follower}` and someone follows on Twitch while live
- **THEN** the text shows their name within a second of the event reaching Clutch

#### Scenario: Session counts reset
- **WHEN** a new stream starts
- **THEN** every `session.*` variable is 0

#### Scenario: Setting a channel variable
- **WHEN** a macro step or remote client sets `followers.twitch`
- **THEN** nothing changes and the result says channel variables are read-only

### Requirement: Stream event trigger
The system SHALL offer a macro trigger that fires on a stream event of a chosen kind, optionally
limited to one platform and a minimum amount. While its macro runs, the event's name, amount,
months, platform and message SHALL be available as `event.*` variables.

#### Scenario: Raid of 10 or more
- **WHEN** a macro has a Stream event trigger for raids of at least 10 and a raid of 25 viewers arrives
- **THEN** the macro runs and `event.amount` is 25

#### Scenario: Smaller raid
- **WHEN** a raid of 3 viewers arrives for that macro
- **THEN** the macro doesn't run
