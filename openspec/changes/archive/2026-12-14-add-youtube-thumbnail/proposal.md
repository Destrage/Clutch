# Change: YouTube thumbnail from the Go live window

## Why
A YouTube live's thumbnail is what people see in the feed before they click. Today it has to be set
by hand in YouTube Studio, on each broadcast, often while the streamer is already in game. Clutch
already sets the title, description and category of the broadcast; the thumbnail is the one piece
of what viewers see that still needs Studio.

## What Changes
- **Thumbnail on the YouTube card:** the YouTube section of the Go live window (and offline Stream
  details) gets a **Thumbnail** field with a small preview, **Choose image…**, **Use the canvas
  now** and **Remove**.
- **Saved with the setup's details:** the chosen image is part of the setup's named set of stream
  details, like the title, so the Apex setup keeps the Apex thumbnail. Clutch copies the image into
  its own folder (`thumbnails/` in the Clutch data folder) so moving or deleting the original
  doesn't lose it.
- **Snapshot of the canvas:** **Use the canvas now** takes the current frame of the canvas that
  YouTube destination streams, scaled to 1280×720 (16:9) or 720×1280 (9:16), saved as JPEG.
- **Sent when the broadcast is set up:** after the broadcast is created or updated, Clutch uploads
  the image with YouTube's `thumbnails.set` (the scope Clutch already has, `youtube.force-ssl`,
  allows it). While live, **Save** in Edit details replaces it.
- **YouTube's limits, said plainly before sending:** JPEG or PNG, at most 2 MB (Clutch re-encodes a
  larger image as JPEG to fit), and custom thumbnails need a channel with intermediate features
  (phone verification). If YouTube refuses for that reason, the broadcast still goes live and the
  message says how to turn the feature on; the thumbnail failing never holds the stream back.
- **Frame readback:** a way to read one finished canvas frame back from the GPU as an image. The
  MCP canvas preview in `add-mcp-stream-control` uses the same readback.

## Impact
- Affected specs: streaming (stream details), and the frame readback shared with remote-api.
- Affected code: `apps/estream` (`golive.rs` form and apply, `youtube.rs` thumbnails upload,
  `settings.rs` stream details field), `ui/golive.slint`, engine/GPU readback (`estream-engine`,
  `estream-gpu`).
- Settings format: `BroadcastDetails` gains an optional `thumbnail` path; older settings load
  without it.
- Quota: `thumbnails.set` costs 50 units of the YouTube API's daily 10,000, sent once per go-live
  and once per Save while live.
