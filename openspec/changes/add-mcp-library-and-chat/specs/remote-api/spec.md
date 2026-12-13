## ADDED Requirements

### Requirement: MCP live numbers and chat
The MCP server SHALL offer read-only tools for the viewers on each platform while live, the number
of chat messages since the stream started, and the most recent messages of the combined chat (at
most 200, optionally since a time or for one platform). MCP SHALL NOT send chat messages or
moderate.

#### Scenario: Reading chat
- **WHEN** an assistant calls `read_chat` with platform "twitch" while live
- **THEN** it gets the latest Twitch messages with author, text and time, and nothing is sent to the chat

### Requirement: MCP recordings
The MCP server SHALL offer a tool that lists recent recordings and clips with their file path,
length, start time, setup and markers, each marker with its time in the file.

#### Scenario: Markers for Shorts
- **WHEN** an assistant added two markers during a recording and lists recordings after it stops
- **THEN** that recording is listed with both markers and their times in the file

### Requirement: Settings backups
The system SHALL let the user, and MCP clients, save a named backup of Clutch's settings, list
backups and restore one. Stream keys SHALL stay encrypted in backups. Restoring SHALL be refused
while live or recording, SHALL first back up the current settings, and from MCP SHALL need the
user's permission to change outputs.

#### Scenario: Restore while live
- **WHEN** a backup is restored while streaming
- **THEN** nothing changes and the message says to end the stream first

#### Scenario: Backup before changes
- **WHEN** an assistant calls `backup_settings` with the name "before golive prep"
- **THEN** a backup with that name appears in the list in Settings → Updates
