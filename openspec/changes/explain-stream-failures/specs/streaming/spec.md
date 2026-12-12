## MODIFIED Requirements

### Requirement: Automatic Reconnect
When a connection that was live fails, the system SHALL reconnect with exponential back-off up
to a configurable number of attempts, starting each new connection with a keyframe. A connection
SHALL count as live after 10 seconds without an error. Before a destination has been live, it
SHALL give up after 3 tries, and at once when the server refuses the stream.

#### Scenario: Server comes back
- **WHEN** a live stream's server becomes unreachable and is reachable again later
- **THEN** the stream shows "Reconnecting", then connects and delivers video starting at a keyframe

#### Scenario: Stop while connecting
- **WHEN** the user stops while a connection attempt is hanging
- **THEN** the stream stops within 2 seconds

#### Scenario: First connection fails
- **WHEN** the user goes live and the server can't be reached
- **THEN** the destination shows "Connecting (try 2 of 3)…", then fails after the third try

#### Scenario: Stream refused
- **WHEN** the user goes live and the server closes the stream after connecting
- **THEN** the destination fails at once without retrying

#### Scenario: Dropped right after connecting
- **WHEN** a live stream reconnects and each new connection drops within 10 seconds
- **THEN** each drop counts as a failed attempt, and the stream gives up after the attempt limit

## ADDED Requirements

### Requirement: Plain connection failure messages
When a destination fails, the system SHALL say why in plain words, telling apart a server name
that doesn't resolve, a server that doesn't answer, a server that refuses the stream, and a
connection that closed right after it started. Each message SHALL say what to check. The raw
error SHALL go to the log only.

#### Scenario: Wrong stream key
- **WHEN** the server accepts the connection and then closes it before the stream starts
- **THEN** the message says the server refused the stream, the key is probably wrong or expired,
  and to paste it again or use Get stream key

#### Scenario: Unknown server
- **WHEN** the server address doesn't resolve
- **THEN** the message says the server couldn't be found and to check the connection or address

#### Scenario: No answer
- **WHEN** the server name resolves but nothing answers
- **THEN** the message says the server didn't answer and to check the connection, a firewall or
  a VPN
