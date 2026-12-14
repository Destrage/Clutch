## MODIFIED Requirements

### Requirement: Sections
The app SHALL have a sidebar with Studio, Clips, Montages and Automation, and these sections SHALL
be pages rather than dialogs. Chat SHALL be shown on the Live deck while streaming and SHALL NOT
have its own page.

#### Scenario: Opening Clips
- **WHEN** the user clicks Clips in the sidebar
- **THEN** the clips page replaces the studio in the main area, and Studio returns to it

#### Scenario: No Chat page
- **WHEN** the user looks at the sidebar
- **THEN** there is no Chat item

## ADDED Requirements

### Requirement: Chat Only While Streaming
Clutch SHALL read chat (Twitch, Kick and YouTube readers and the platforms' chat pages) only while
it is streaming. When the stream ends it SHALL close the chat connections and unload the chat
pages, keeping the platform sign-ins.

#### Scenario: Off air
- **WHEN** Twitch and YouTube are connected and Clutch is not streaming
- **THEN** no chat connection is open and no chat page is loaded

#### Scenario: Going live
- **WHEN** a stream starts
- **THEN** chat starts and shows on the Live deck

#### Scenario: Recording only
- **WHEN** the user records without streaming
- **THEN** no chat is read
