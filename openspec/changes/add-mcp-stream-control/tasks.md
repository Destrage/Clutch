## 1. Stream details
- [ ] 1.1 `Studio` trait: read and save the open setup's details per platform, and apply while live
      (reusing `golive` apply and its title checks)
- [ ] 1.2 `get_stream_details` and `set_stream_details` tools, with the vertical canvas reported as
      Studio-only plus the Studio link
- [ ] 1.3 While live, `set_stream_details` needs "Allow going live and stopping outputs"

## 2. What went live
- [ ] 2.1 YouTube: read the live broadcast back (`liveBroadcasts.list`, cached 30 s)
- [ ] 2.2 `get_live_outputs`; `start_streaming` returns the same list once outputs connect

## 3. Outputs
- [ ] 3.1 `list_outputs` and `set_output` (enabled, canvas) through the Stream page's settings path
- [ ] 3.2 `start_output`, `stop_output`, `restart_output` through the Live panel's per-destination
      start and stop; refused without the permission

## 4. Canvas picture
- [ ] 4.1 `get_canvas_image` with the shared frame readback, scaled to 1280 px, JPEG image result

## 5. Safety and checks
- [ ] 5.1 Test: no MCP tool except set_mute / set_volume changes mute or volume (scene switch,
      template apply)
- [ ] 5.2 Tests in `crates/estream-api/tests/mcp.rs` for each tool, refusals and no secrets
- [ ] 5.3 Real check with an unlisted YouTube stream: details round trip, restart only YouTube
- [ ] 5.4 Docs (remote-control.md) and TESTING.md
