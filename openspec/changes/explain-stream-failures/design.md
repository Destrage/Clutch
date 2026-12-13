# Design: explain-stream-failures

## Telling failures apart
FFmpeg gives the same "I/O error" for a name that doesn't resolve and for a server that closes
the stream after the publish command (seen on Twitch, YouTube and Kick with made-up keys). Its
own log lines ("Failed to resolve hostname") are not returned to the caller. So after a failed
connect, the send thread classifies the failure itself:

1. Resolve the host with `ToSocketAddrs`. Failure → `NotFound`.
2. For RTMP, RTMPS and WHIP (TCP): `TcpStream::connect_timeout` to the first address, 3 s.
   Failure → `NoAnswer`.
3. The server is reachable but the connect failed → `Refused` (in practice, the key).
4. Connected, then an error within 10 s → `ClosedEarly`.

Anything else (encoder, muxer) keeps its current text. SRT and RIST run over UDP, where a TCP
probe says nothing: they stop after step 1, and an unresolved name is still `NotFound`.

The probe runs on the destination's send thread, which already blocks on the network. It runs
only after a failure, never before a normal connect, so going live is not slower.

## Retry policy
`send_loop` keeps one flag, `was_live`: set once a connection has stayed up for `STABLE_AFTER`
(10 s). Before that:
- the state is `Connecting` (never `Reconnecting`), and `net.attempt` drives "try N of 3";
- `Refused` fails at once: the same key will be refused again;
- other failures stop after `FIRST_TRIES` (3), with the settings' delay (2 s, 4 s).

After `was_live`, behaviour is today's: back-off up to `max_retries`, and the attempt count
resets only when a new connection reaches `STABLE_AFTER`. That last part also ends the endless
connect-drop loop for a stream that was live.

## Messages
`failure.rs` holds `enum Failure { NotFound, NoAnswer, Refused, ClosedEarly }` and its message.
The messages name no platform: the app prefixes the destination's name, as it does today
("Twitch: The server refused the stream…").
