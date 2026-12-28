## ADDED Requirements
### Requirement: TikTok destination
Clutch SHALL offer TikTok as a streaming platform with a button to the page that shows its server
and key, and with recommended bitrates for a portrait canvas.

#### Scenario: Setup with a portrait canvas
- **WHEN** the user adds TikTok and the setup has a portrait canvas
- **THEN** the destination sends that canvas

#### Scenario: Only a landscape canvas
- **WHEN** the user adds TikTok and every canvas is landscape
- **THEN** Clutch says that TikTok adds black bars and offers to add a portrait canvas

### Requirement: TikTok key when going live
The Go Live box SHALL let the user replace the TikTok server and key before starting, and SHALL
store the key encrypted.

#### Scenario: New key
- **WHEN** the user pastes a new TikTok key in the Go Live box and goes live
- **THEN** Clutch streams with the new key and keeps it for next time

### Requirement: Facebook setup steps
Clutch SHALL explain how to turn on Facebook's persistent stream key and what an account needs
before it can go live, with a button that opens Live Producer.

#### Scenario: Adding Facebook
- **WHEN** the user adds a Facebook destination
- **THEN** the steps for the persistent key and the account requirements are shown with it

### Requirement: Reason for a refused connection
When TikTok or Facebook refuses the connection, Clutch SHALL name the likely cause.

#### Scenario: Old TikTok key
- **WHEN** TikTok refuses the saved key
- **THEN** Clutch says that the key may be from an earlier LIVE and opens the key field
