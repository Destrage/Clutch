# Change: Stream details, outputs and canvas pictures over MCP

## Why
An assistant that runs a channel through Clutch's MCP can switch scenes and go live, but can't see
or change what the stream says about itself (title, category, privacy, latency), which destinations
are on and which canvas each sends, or what a canvas looks like. On 2026-12-13 a channel assistant
had to read the settings file, the public watch page and screenshots of the streamer's screen
(while they were gaming) to check a vertical YouTube setup. Restarting one platform also meant
ending the stream everywhere.

## What Changes
- **`get_stream_details` / `set_stream_details`:** read and set the open setup's details for one
  platform (YouTube, Twitch, Kick): title, description (YouTube), category or game, tags (Twitch),
  language (Twitch), privacy, made for kids and latency (YouTube), and the named set to use. Before
  going live this saves the setup's details as the Go live window's Save does; while live it
  updates the platform as Edit details does. Values the platform refuses come back with the same
  plain reasons as in the window (for example a YouTube title over 100 characters).
- **YouTube's vertical canvas is reported, not set:** YouTube's Data API has no field for Studio's
  Vertical canvas (Off / Auto / Encoder). `get_stream_details` says so and returns the Studio link
  for the broadcast, as the Go live window's note does, so the assistant can tell the user what to
  change instead of guessing.
- **What went live (`get_live_outputs`):** for each running destination: platform, destination
  name, canvas and output size, state (connecting, live, reconnecting), and for YouTube the
  broadcast id, watch link, and the privacy and latency YouTube reports for the broadcast (read back
  with `liveBroadcasts.list`, not what Clutch meant to send). `start_streaming` returns the same.
- **Outputs (`list_outputs`, `set_output`):** list destinations with enabled state, platform, feed
  (YouTube horizontal or vertical), canvas and whether it's running; turn one on or off for the next
  Go live, and change its canvas. These go through the same settings paths as the Stream page, so
  the open setup's files are never edited behind the app's back.
- **One output at a time (`start_output`, `stop_output`, `restart_output`):** start, stop or
  reconnect one destination while the others keep streaming, using the Live panel's existing
  per-destination start and stop.
- **Canvas picture (`get_canvas_image`):** returns a still JPEG of a canvas's current frame (or the
  program), at most 1280 px on the long side, as an MCP image result. Uses the frame readback from
  `add-youtube-thumbnail`.
- **Permissions:** anything that changes what's on air needs the existing "Allow going live and
  stopping outputs" setting: `set_stream_details` while live, `start_output`, `stop_output`,
  `restart_output`. Saving details or output choices before going live doesn't. No tool returns a
  stream key.
- **Audio stays as the user set it:** no MCP tool except `set_mute` and `set_volume` changes a
  source's mute or volume, including when it switches scenes or applies a template.

## Impact
- Affected specs: remote-api (MCP tools, MCP safety).
- Affected code: `crates/estream-api` (`mcp/tools.rs`, `studio.rs` trait), `apps/estream`
  (`app.rs` Studio implementation, `golive.rs` reused for details, `youtube.rs` broadcast read
  back), frame readback shared with `add-youtube-thumbnail`.
- YouTube API quota: `get_live_outputs` reads the broadcasts and streams, about 4 units a call of
  the daily 10,000.
