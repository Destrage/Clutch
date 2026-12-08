# Change: YouTube vertical feed (dual-format live)

## Why
YouTube can take two feeds for one live stream: the horizontal one and a separate vertical one,
each on its own stream key ("Vertical canvas → Encoder" in YouTube Studio's Stream page). Viewers
on the Shorts feed get the vertical feed, everyone else the horizontal one, with one link, one
notification and one chat. Without it YouTube centre-crops the horizontal stream.

Clutch already has canvases of both shapes, but a YouTube destination means "the broadcast":
a second YouTube destination would get its own Go live section, create or update a second
broadcast, open a second chat and status watch. Streamers have to fall back to a Custom RTMP
destination and copy the vertical key by hand, and lose "Get stream key".

## What Changes
- **Feed** on a YouTube destination (Settings → Stream): **Horizontal** (default; what every
  YouTube destination is today) or **Vertical (dual format)**.
- **Add vertical feed** on a horizontal YouTube destination: adds a destination named
  "<name> Vertical" with the same server, encoder and audio settings, Feed set to Vertical, on
  the first canvas taller than it is wide (else the destination's own canvas), and fills its key
  from the account when YouTube is connected.
- **Get stream key** on a vertical feed: the channel's stream whose title contains "vertical"
  (YouTube Studio makes "Vertical stream key"), preferring one no broadcast is bound to. Without
  one, it says to choose Vertical canvas → Encoder in YouTube Studio first. The YouTube API has
  no field that marks a stream as a broadcast's vertical feed, so the title is the only signal.
- A vertical feed is only a video output. It has no Go live section and never creates, updates,
  binds or deletes a broadcast; its key is not switched to the chosen broadcast's stream; it has
  no chat, viewer count, share link or YouTube status watch of its own. The horizontal feed's
  broadcast is the stream.
- While the stream announces itself, a vertical feed counts as YouTube (waits for YouTube to
  start the broadcast, like the horizontal feed).
- Settings from before this change load with Feed = Horizontal, so nothing changes for anyone who
  doesn't pick it.

## Impact
- Affected specs: streaming (new requirement "YouTube vertical feed").
- Affected code: `apps/estream` (`settings.rs` feed field, `youtube.rs` vertical stream lookup,
  `app.rs` key fill, chat targets, viewers, YouTube status, stop, announce, `golive.rs` sections,
  `share.rs`, Settings form and `ui/overlays.slint` destination editor).
- No API quota change: the vertical lookup reuses the `liveStreams.list` call "Get stream key"
  already makes.
