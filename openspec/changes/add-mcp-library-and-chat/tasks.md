## 1. Live numbers and chat
- [x] 1.1 `get_live_numbers` from the Live deck's viewer counts and a chat message counter
- [x] 1.2 `read_chat` from the combined chat buffer (limit, since, platform), read only

## 2. Recordings
- [x] 2.1 `list_recordings` from the clip library, with markers and their times

## 3. Pages
- [x] 3.1 `reload_browser_sources` for every page source in the open setup

## 4. Settings backups
- [x] 4.1 `backups.rs`: named backups in `backups/`, list, restore (backup of current first;
      refused while live or recording)
- [x] 4.2 Settings → Updates: Back up, list, Restore (built; not yet seen on screen)
- [x] 4.3 MCP tools; restore needs "Allow going live and stopping outputs"

## 5. Checks
- [x] 5.1 Tests in `crates/estream-api/tests/mcp.rs`; no stream keys or tokens in any result
- [ ] 5.2 Real stream: viewers and chat match the Live deck
- [ ] 5.3 Docs (remote-control.md) and TESTING.md
