# Change: Spend less of YouTube's shared API quota, and let power users bring their own

## Why
Every copy of Clutch signs in to YouTube through the same Google Cloud project, and that project
has one daily YouTube Data API quota: 10,000 units, shared by every Clutch user, reset at midnight
Pacific time. On 2026-12-13 it ran out (10,013 units), and from then on YouTube sign-in, stream
details, chat and viewer counts failed for everyone until the reset.

The console's numbers for that day show where it went:
- reading chat, 2,639 calls at 5 units each: YouTube ends each streaming chat call after about 10
  seconds (tested 2026-12-14 with `tools/youtube-chat-stream-test.ps1`: 10.4 to 11 s over both
  HTTP/1.1 and HTTP/2, quiet or busy, so the cap is YouTube's and another protocol doesn't help),
  and Clutch called again a second later; two copies of Clutch read the same chat during test
  streams;
- looking for a live broadcast, 2,834 calls: the chat reader checked every 20 s whenever YouTube
  was connected, even when Clutch wasn't streaming;
- viewer counts, two calls every 30 s while live; going-live and detail changes (50 units for
  each `videos.update` and thumbnail).

With more users, a shared 10,000 units lasts a handful of streams a day. Clutch needs a larger
quota from Google (a quota extension, applied for separately; the answers are in
`quota-extension.md`), and it must use as little as it can so that extension goes a long way.

## What Changes
- **Nothing while off air:** YouTube chat, viewer counts and channel numbers make no YouTube
  calls unless Clutch is streaming to YouTube. Sign-in, Stream details and Go live still call
  YouTube when the user uses them.
- **Chat only when something uses it:** the YouTube chat reader runs only while the chat panel is
  open, a chat or alert overlay is in a scene, or a macro has a Stream event trigger. Otherwise
  the chat panel says chat is paused to save YouTube's daily allowance, with **Read chat** to
  start it.
- **Quiet chats are asked less often:** after a chat call that brought messages, the next starts
  after 2 s; after one that brought none, after 30 s.
- **Fewer calls for numbers:** viewer counts reuse the live video found last time (one call
  instead of two every 30 s); likes and subscribers are fetched every 5 minutes instead of every
  minute.
- **Plain quota message:** when the quota is used up, Clutch says so in plain words with the
  local time it starts again, and pauses YouTube polling until then instead of retrying.
- **Usage counter:** Clutch counts the units it spends per Pacific day (from the published cost
  of each call) and shows it in Settings → Stream → YouTube ("YouTube calls today: 1,240 units"),
  and in the log, so real per-stream numbers are known.
- **Your own Google project (advanced):** Settings → Stream → YouTube → **Use my own Google
  project** takes an OAuth client ID and secret from the user's own Google Cloud project. Sign-in
  and every YouTube call then use that project and its own 10,000 units. Off by default; the
  secret is stored encrypted like stream keys.

## Impact
- Affected specs: streaming (YouTube calls and quota).
- Affected code: `apps/estream` `livechat/youtube.rs` and `livechat/mod.rs` (on-air flag, gaps,
  "in use"), `viewers.rs`, `channel.rs` (intervals), `youtube.rs` (usage counting, own client,
  quota pause), `http.rs` (plain errors), `settings.rs` (own client), Settings → Stream UI.
- Not in this change: the quota extension itself (a Google form the maintainer submits).
