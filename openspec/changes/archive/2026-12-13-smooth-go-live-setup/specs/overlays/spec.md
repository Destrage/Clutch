## ADDED Requirements

### Requirement: Alerts without a connected account
While no Twitch, YouTube or Kick account is connected, the Alerts source's settings SHALL say
that alerts need a connected account and SHALL offer a button that opens Settings → Stream.
Nothing about it SHALL be drawn on the canvas.

#### Scenario: No account
- **WHEN** the user selects the Alerts source and no account is connected
- **THEN** its settings say alerts need a connected account, with a button to open Settings →
  Stream

#### Scenario: Account connected
- **WHEN** an account is connected
- **THEN** the note is not shown
