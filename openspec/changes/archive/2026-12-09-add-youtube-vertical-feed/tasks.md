## 1. Settings
- [x] 1.1 `YouTubeFeed` (Horizontal default, Vertical) on `DestinationConfig`, saved as
      `youtube_feed`; old settings load as Horizontal (test)
- [x] 1.2 A helper that says whether a destination is the YouTube broadcast (YouTube and
      Horizontal) or a vertical feed

## 2. Vertical stream key
- [x] 2.1 `youtube.rs`: pick the vertical stream from `liveStreams.list` (title contains
      "vertical", prefer one no broadcast is bound to); error that points to Studio's
      Vertical canvas → Encoder when there is none (tests)
- [x] 2.2 Get stream key and the fill on connect use it for vertical feeds

## 3. Only the horizontal feed is the broadcast
- [x] 3.1 Go live window: no section for a vertical feed (window and hotkey starts)
- [x] 3.2 YouTube status watch, broadcast clean-up on stop, chat targets, viewers and share links
      only use the horizontal feed
- [x] 3.3 Announcing: a vertical feed waits for YouTube like the horizontal feed

## 4. Settings → Stream
- [x] 4.1 Feed select on YouTube destinations, with a hint
- [x] 4.2 Add vertical feed button on a horizontal YouTube destination (copies settings, picks
      the first portrait canvas, fills the key when connected)

## 5. Check
- [x] 5.1 `cargo fmt`, `cargo clippy`, `cargo test` for `estream`
- [ ] 5.2 In the app: add a vertical feed, Get stream key fills it, Go live shows one YouTube
      section, both feeds connect
