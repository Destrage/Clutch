# Change: Sounds for problems while live

## Why
Reconnects and failed streams are only shown in Clutch's window. With one monitor and a game in
fullscreen, a streamer can lose the stream, or talk with the microphone muted, without knowing.

## What Changes
- **Connection sounds, on by default.** One sound when a live destination loses its connection, one
  when it is back, and one when it stops because of an error. Ending the stream yourself is silent.
- **Muted microphone sound, off by default.** Plays once when every microphone has been muted for
  30 seconds while live. Unmuting resets it. Push to talk doesn't count as muted.
- **Settings.** A switch for each, a shared volume and a Play button, beside the event sounds. The
  chat header's bell doesn't mute these.
- **Several at once.** Destinations that drop together make one sound, and a connection that keeps
  dropping makes at most one "lost" sound every 30 seconds.
- **Who hears it.** The sounds play on the monitoring device and are never added to the stream or
  recordings. Desktop Audio normally leaves out what Clutch plays, but not while it is leaving out a
  game's sound instead, or when it captures a chosen device. The settings say so when that applies.

## Impact
- Affected specs: `streaming`
- Affected code: `apps/estream` (`app.rs`, `settings.rs`, settings UI), new sound files
