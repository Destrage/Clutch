## MODIFIED Requirements

### Requirement: Health Alerts
The system SHALL detect rendering lag, encoder overload, network congestion and reconnects,
sustained high CPU or GPU load, and low disk space while recording. It SHALL raise an alert
only after the condition persists and clear it after it has subsided. Each alert SHALL explain
the problem and suggest a fix. The studio SHALL show the overall health at all times and
announce each new alert once.

#### Scenario: Encoder can't keep up
- **WHEN** a software encoder drops more than 1 % of frames for several seconds
- **THEN** the status bar turns to a warning, a toast says the encoder is overloaded, and Stats
  suggests a hardware encoder or a faster preset

#### Scenario: Problem goes away
- **WHEN** the condition behind an alert stops for the calm period
- **THEN** the alert clears and the status bar returns to good

#### Scenario: Disk filling up
- **WHEN** recording with less than 10 minutes of space left at the current bitrate
- **THEN** a problem alert shows the minutes remaining and suggests freeing space

## ADDED Requirements

### Requirement: Overload Advice Fits the Setup
Encoder overload advice SHALL name what helps in the current setup. It SHALL suggest a hardware
encoder only when a software encoder is in use. The log SHALL record each alert's numbers.

#### Scenario: Hardware encoder can't keep up with several encodes
- **WHEN** a hardware encoder running several encodes drops more than 1 % of frames for several seconds
- **THEN** the alert suggests sharing an encode, a faster preset, or a smaller or slower output,
  and the log records the share of frames dropped
