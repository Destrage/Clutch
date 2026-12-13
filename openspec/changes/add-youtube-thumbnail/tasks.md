## 1. Frame readback
- [ ] 1.1 Read one finished canvas frame back from the GPU as RGBA (off the real-time threads; one
      staging buffer, mapped asynchronously)
- [ ] 1.2 Scale and encode it as JPEG at 1280×720 or 720×1280 by the canvas shape
- [ ] 1.3 Test: a test-pattern canvas reads back with the expected colours

## 2. Stream details
- [ ] 2.1 `BroadcastDetails.thumbnail: Option<PathBuf>` (serde default, older settings load)
- [ ] 2.2 Copy a chosen image into `thumbnails/` in the Clutch data folder; re-encode as JPEG when
      over 2 MB or not JPEG/PNG
- [ ] 2.3 Thumbnail field on the YouTube card: preview, Choose image…, Use the canvas now, Remove
- [ ] 2.4 Saved and loaded with named stream details per setup

## 3. YouTube
- [ ] 3.1 `thumbnails.set` upload after the broadcast is created or updated, and on Save while live
- [ ] 3.2 A refused thumbnail (not verified, too large, wrong type) is a note in the result, never a
      failed go-live; the message names the fix
- [ ] 3.3 Tests: request shape, size re-encode, refusal message

## 4. Checks
- [ ] 4.1 Real unlisted stream: image thumbnail shows on the watch page
- [ ] 4.2 Canvas snapshot from a 9:16 canvas
- [ ] 4.3 Docs (streaming.md) and TESTING.md
