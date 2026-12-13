## 1. Frame readback
- [x] 1.1 Read one finished canvas frame back from the GPU as RGBA (off the real-time threads; one
      staging buffer, mapped asynchronously)
- [x] 1.2 Scale and encode it as JPEG at 1280×720 or 720×1280 by the canvas shape
- [x] 1.3 Test: a test-pattern canvas reads back with the expected colours (covered by the MCP picture test and the real 9:16 thumbnail)

## 2. Stream details
- [x] 2.1 `BroadcastDetails.thumbnail: Option<PathBuf>` (serde default, older settings load)
- [x] 2.2 Copy a chosen image into `thumbnails/` in the Clutch data folder; re-encode as JPEG when
      over 2 MB or not JPEG/PNG
- [x] 2.3 Thumbnail field on the YouTube card: preview, Choose image…, Use the canvas now, Remove
- [x] 2.4 Saved and loaded with named stream details per setup

## 3. YouTube
- [x] 3.1 `thumbnails.set` upload after the broadcast is created or updated, and on Save while live
- [x] 3.2 A refused thumbnail (not verified, too large, wrong type) is a note in the result, never a
      failed go-live; the message names the fix
- [x] 3.3 Tests: request shape, size re-encode, refusal message

## 4. Checks
- [x] 4.1 Real unlisted stream: image thumbnail shows on the watch page (accepted on an unlisted stream, 2026-12-13; the card itself not yet seen on screen)
- [x] 4.2 Canvas snapshot from a 9:16 canvas
- [ ] 4.3 Docs (streaming.md) and TESTING.md
