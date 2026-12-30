# Change: Let source recordings leave out the full mix

## Why
A source recorded to its own file gets two audio tracks: its own sound and the full mix. Someone who only
wants the game's sound has to remove the second track in the editor every time, and when the source is
all that is heard, both tracks are the same (asked by the user, 2026-12-30).

## What Changes
- **Settings → Recording → Sources in their own files**: an "Include the full mix" switch, on by default.
- Off, a source with sound is written with its own sound as the only track.
- A source without sound, such as a webcam, keeps the full mix, so its file is never silent and can still
  be lined up with others.

## Impact
- Affected specs: recording (added requirement). Builds on `add-source-recording`.
- Affected code: `crates/estream-media` (setting, tracks of a source's file), `apps/estream` (settings page).
- Cost: one audio encode less for each recorded source when off.
- Older versions ignore the setting and write both tracks.
- Not included: a choice per source.
