# Change: TikTok as a platform, and an easier Facebook setup

## Why
TikTok only works as a custom server today, with nothing that says where its key comes from, which
canvas to send or which bitrate to use. Facebook is in the platform list, but nothing explains the
key that can be saved once, or why a new account can't go live.

## What the platforms offer
Read 2026-12-28. TikTok's own help and developer pages didn't load, so its facts come from other
services' guides and have to be confirmed on a real account.

**Facebook** (developers.facebook.com, Live Video API)
- A **persistent stream key** from Live Producer can be reused for every stream.
- After a dropped connection there are 2 to 3 minutes to come back to the same stream.
- The account has to be 60 days old, and a Page or professional profile needs 100 followers.
- 1080p60 at 4,500 to 9,000 kb/s, 1080p30 at 3,000 to 6,000, keyframes every 2 seconds, sound
  required, at most 8 hours.
- An API gives comments as they are written. An app may only use it for people outside its own team
  after **Business Verification**, and App Review for the live video permissions.

**TikTok** (Restream and Streamloop guides; TikTok's terms of service)
- A server and key exist only for accounts that TikTok gave access to streaming software. Guides
  name 1,000 followers and an age of 18, and say it differs by region.
- The key is in LIVE Producer (livecenter.tiktok.com/producer). TikTok doesn't say how long it
  lasts, so it has to be treated as a new key for every LIVE.
- Portrait is recommended; a landscape picture gets black bars. About 2,500 kb/s, 1080p or 720p.
- No official way to read LIVE chat was found. Unofficial libraries exist, but TikTok's terms
  forbid automated scripts that collect information from it.
- TikTok has been blocked in India since 2020.

## What Changes
- **TikTok in the platform list**, in Settings → Stream and the Go Live box: a button to the page
  with its server and key, its recommended bitrates, and a portrait canvas picked when the setup
  has one. With only a landscape canvas, Clutch says that TikTok adds black bars and offers to add
  a portrait one.
- **A fresh TikTok key when going live.** The Go Live box shows the TikTok key field, with the last
  server and key filled in, so a new key can be pasted without opening Settings. The key is
  stored encrypted, like every stream key.
- **Facebook setup in steps**: where to tick the persistent key in Live Producer, a button that
  opens it, and what an account needs before it can go live.
- **Clear reasons.** When either platform refuses the connection, Clutch names the likely cause: an
  old TikTok key, or an account that isn't allowed to go live yet.
- **Share link** for a Facebook Page or a TikTok name, from the destination's Channel field.

## Left out
- **TikTok chat, viewers and gifts**: no official way, and the unofficial ones go against its terms.
- **Connecting a Facebook account** (comments, creating the stream, its title): possible, but only
  with a Meta app that belongs to a verified business. This is a separate change if that is wanted.
  Streaming to Facebook doesn't need it.

## Impact
- Affected specs: `streaming`, `chat`
- Affected code: `crates/estream-media` (`settings.rs`), `apps/estream` (`golive.rs`, `share.rs`,
  `chat.rs`, settings and Go Live UI), `estream-api` platform lists
- Needs a TikTok account with key access, in a country where TikTok works, to be confirmed fully
