# Change: Don't announce unlisted or private YouTube streams

## Why
A webhook with "Post when I go live" posts on every stream. A test or members-only stream on
YouTube set to Unlisted or Private still gets announced to the Discord channel, with its link,
which is the opposite of what Unlisted is for.

## What Changes
- New Sharing setting (Settings → Stream → Sharing): **Skip unlisted and private YouTube**
  (under Discord), on by default.
- With it on, the go-live announcement treats a YouTube destination whose broadcast privacy is
  Unlisted or Private as not public:
  - every streamed destination is a non-public YouTube broadcast (a vertical feed counts as its
    broadcast): nothing is posted automatically;
  - other platforms (Twitch, Kick, ...) are live too: the post goes out without the YouTube link.
- The privacy is the one Clutch applied to the broadcast for this stream (the Go live window, or
  the setup's saved details when the window is skipped).
- Post to Discord in Share is unchanged: it still posts on request, with every link.
- Off: announcements work as today.

## Impact
- Affected specs: streaming (Discord Announcements).
- Affected code: `apps/estream` (`settings.rs` ShareSettings field, `share.rs` which destinations
  are hidden, `app.rs` announce, share links and webhook test, Sharing settings form in `ui/`).
- No new API calls: the privacy is already known from the broadcast details.
