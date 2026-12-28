## ADDED Requirements
### Requirement: Rumble chat
With Rumble connected, Clutch SHALL show Rumble's chat messages in the combined chat and the chat
overlay, each message once.

#### Scenario: Message on Rumble
- **WHEN** a viewer writes in the chat of the user's live Rumble stream
- **THEN** the message appears in the combined chat with the viewer's name and Rumble's mark

#### Scenario: Replying
- **WHEN** the user writes a reply while Rumble is one of the live platforms
- **THEN** the reply goes to the platforms that accept it, and Clutch says that Rumble's chat is read-only

#### Scenario: Only Rumble
- **WHEN** Rumble is the only platform whose chat is read
- **THEN** the message box is off and says to reply on Rumble

### Requirement: Rumble events
With Rumble connected, Clutch SHALL turn new rants, follows, subscriptions and gifted subscriptions
into stream events, and SHALL NOT repeat events from before the reader started.

#### Scenario: Rant
- **WHEN** a viewer sends a rant
- **THEN** it is highlighted in chat with its amount and can start alerts, sounds and macros
