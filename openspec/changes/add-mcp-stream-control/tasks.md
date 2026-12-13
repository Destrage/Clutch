## 1. Stream details
- [x] 1.1 `Studio` trait: read and save the open setup's details per platform, and apply while live
      (reusing `golive` apply and its title checks: a Go live window that isn't shown)
- [x] 1.2 `get_stream_details` and `set_stream_details` tools, with the vertical canvas reported as
      Studio-only plus the Studio link
- [x] 1.3 While live, `set_stream_details` needs "Allow going live and stopping outputs"

## 2. What went live
- [x] 2.1 YouTube: read the live broadcast back (`broadcasts()`, about 4 API units a call)
- [x] 2.2 `get_live_outputs`; `start_streaming` returns the outputs list with a pointer to it

## 3. Outputs
- [x] 3.1 `list_outputs` and `set_output` (enabled, canvas) through the Stream page's settings path
- [x] 3.2 `start_output`, `stop_output`, `restart_output` through the Live panel's per-destination
      start and stop; refused without the permission

## 4. Canvas picture
- [x] 4.1 `get_canvas_image` with a frame readback off the UI thread, scaled, JPEG image result
- [x] 4.2 MCP answers that come later (network, GPU) and image content in the HTTP endpoint

## 5. Safety and checks
- [ ] 5.1 Test: no MCP tool except set_mute / set_volume changes mute or volume (scene switch,
      template apply). Holds by construction today (no other tool writes audio); no test yet
- [x] 5.2 Tests in `crates/estream-api/tests/mcp.rs` for each tool, refusals and no secrets; app
      tests for filling the form by name
- [x] 5.3a Test copy (fake SRT destinations): list/set outputs, canvas pictures of 16:9 and 9:16,
      start/stop/restart one destination while the others keep streaming
- [x] 5.3b Real check with an unlisted YouTube stream: details round trip, YouTube read-back
  (found and fixed: live edits failed without contentDetails; start_streaming called YouTube
  prep a failure)
- [x] 5.4a Docs: remote-control.md (clutch-site branch `mcp-stream-control`, pushed at release)
- [ ] 5.4b TESTING.md steps (with the release)
