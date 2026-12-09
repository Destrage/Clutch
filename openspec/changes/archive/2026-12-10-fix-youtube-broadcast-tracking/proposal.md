# Change: Follow the YouTube broadcast that actually went live; vertical canvas step in Go live

## Why
On Dec 9 the Go live window created a YouTube broadcast, but YouTube went live on YouTube Studio's
own broadcast on the same stream key. The share link and announcement pointed at Clutch's
broadcast, which only showed a waiting preview. When the stream ended, Clutch kept its broadcast:
it only checked that *a* broadcast on the key went live, so the unused one stayed on the channel
as "Upcoming".

A vertical feed only works when the broadcast's Vertical canvas is set to Encoder. YouTube's API
can't set it, so the user must do it in YouTube Studio before each stream. Settings said so in a
long hint that is easy to skip, and the Go live window said nothing.

## What Changes
- The YouTube status check reports which broadcast is live. When it isn't the one Clutch created,
  Clutch deletes its own one right away (only if YouTube says it never went live), points the
  share link and the go-live announcement at the live broadcast, and says so in one toast.
- With a vertical feed in the stream, the Go live window's YouTube section shows one short line:
  set Vertical canvas to Encoder in YouTube Studio, with Open YouTube Studio (the chosen
  broadcast's page, else the Stream page) and, for a new broadcast, Refresh to load and pick the
  broadcast Studio made.
- The Settings hint on a vertical feed is cut to one direct sentence.
- YouTube latency is Clutch's own setting (the setup's, else the last used, else Normal). It is no
  longer copied from a broadcast waiting on the key or from the channel's last broadcast, which
  YouTube Studio may have set to Ultra-low (the cause of the lagging Dec 9 stream).

## Impact
- Affected specs: streaming (new requirements "Following the live YouTube broadcast" and
  "Vertical canvas reminder"; modified "Stream details per setup").
- Affected code: `apps/estream` (`youtube.rs` `LiveState::Live`, `app.rs` YouTube status and
  share link, `golive.rs` and `ui/golive.slint` note and buttons, `ui/overlays.slint` hint).
- No API quota change.
