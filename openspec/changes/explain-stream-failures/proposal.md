# Change: Stream failures that fail fast and say why

## Why
A first-time streamer review found that a stream which can't connect gives no useful answer:

- **A first connection that fails doesn't fail.** Reconnect is on by default with 25 attempts
  and back-off up to 60 s. A wrong server or no internet shows "Reconnecting (attempt N)…" for
  about 21 minutes, although the stream was never live.
- **It can loop forever.** The attempt counter resets on every successful connect, so a server
  that accepts the connection and then drops it is retried without end.
- **The final message is raw.** It reads like `Twitch: Gave up reconnecting to
  rtmp://live.twitch.tv/app/*** after 25 attempts: FFmpeg: I/O error`.

A test with made-up keys (2026-12-13) showed Twitch, YouTube and Kick all accept the connection
and the publish command, then close it within 1–2 s. FFmpeg reports that as "I/O error", the
same text it gives for a server name that doesn't resolve. A refused or silent server gives
"Error number -138 occurred".

## What Changes
- **First connection fails fast:** a destination that hasn't been live in this stream gives up
  after 3 tries (about 6 s) and shows "Connecting (try 2 of 3)…", not "Reconnecting". A server
  that rejects the stream on the first connection fails at once, with no retries. The 25-attempt
  reconnect stays for streams that were live.
- **Short connections are failures:** a connection counts as live (and resets the attempt count)
  only after 10 s without an error. A drop before that is a failed try.
- **Plain reasons:** after a failure, Clutch looks up the server name and tries to reach it, to
  tell apart:
  - the name not resolving: "Couldn't find the server. Check your internet connection or the
    server address."
  - the server not answering: "The server didn't answer. Check your internet connection, or a
    firewall or VPN blocking it."
  - the server closing the stream: "The server refused the stream. The stream key is probably
    wrong or expired: paste it again, or use Get stream key in Settings → Stream."
  - a drop right after connecting: "The connection closed right after it started. Check the
    stream key and your connection."
  
  The toast and the destination row show the plain reason. The raw FFmpeg error stays in the log.

## Impact
- Affected specs: streaming (Automatic Reconnect modified; new: Plain connection failure
  messages).
- Affected code: `crates/estream-media/src/stream.rs` (`send_loop`), a new
  `crates/estream-media/src/failure.rs` (classification and messages), `apps/estream/src/app.rs`
  (the destination row's Connecting text with the try count).
- No settings change: `reconnect`, `max_retries` and `retry_delay_seconds` keep their meaning
  for streams that were live. SRT and RIST (UDP) get the name lookup but no reachability check.
