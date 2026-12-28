# Change: Rumble as a streaming platform

## Why
Rumble only works as a custom server today. There is no chat, viewer count or bitrate advice, and
a stream has to be created on Rumble's site before every session.

## What Rumble offers
From Rumble's help pages, read 2026-12-28:
- **Static stream key** (rumble.com/account/static-stream-key): a server and key that never change.
  With a live stream template attached, Rumble creates the stream itself when the encoder connects.
- **Live Stream API** (rumble.com/account/livestream-api): a private link that returns the live
  stream's title, viewers, likes, recent chat and rants, and the channel's followers and
  subscribers, 50 at most. No sign-in, and no documented way to send chat or change a title.
- No documented browser sign-in for other apps, and no documented way for an app to create a stream.

## What Changes
- **Rumble in the platform list**, in Settings → Stream and the Go Live box, with its name, its
  recommended bitrates (6,000 kb/s for 1080p60, 8,000 at most) and a two-second keyframe interval.
- **Connect Rumble** in two guided steps, each with a button that opens the right Rumble page:
  1. Paste the static key's server and key, and attach a template on Rumble. After that, Go Live in
     Clutch is enough; Rumble Studio isn't needed.
  2. Paste the Live Stream API link. Clutch checks it at once and says whether it works.
  Each step works without the other. Both values are stored encrypted, like stream keys.
- **Chat** from Rumble in the combined chat panel and the chat overlay, with rants highlighted.
- **Events and numbers**: follows, subscriptions, gifted subscriptions and rants for alerts, sounds
  and macros; viewers in the Live panel; follower, subscriber and like variables.
- **A check after going live.** If Clutch is sending but Rumble doesn't report a live stream within
  a minute, Clutch says so and points to the template.

## Limits
- Chat is read-only: Clutch can't reply on Rumble. The reply box leaves Rumble out and says why.
- The title, category and thumbnail come from the Rumble template. Clutch can't change them.
- Clutch never asks for a Rumble password. Unofficial libraries send chat by signing in with one;
  that is left out.
- TikTok and Facebook accounts are separate changes.

## Impact
- Affected specs: `streaming`, `chat`
- Affected code: `crates/estream-media` (`settings.rs`), `apps/estream` (new `rumble.rs`,
  `livechat/rumble.rs`, `viewers.rs`, `channel.rs`, `golive.rs`, `share.rs`, `settings.rs`,
  settings and Go Live UI)
- Builds on the `fix-far-servers` branch, which makes streaming to Rumble work from far away
