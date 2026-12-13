## 1. Live numbers and chat
- [ ] 1.1 `get_live_numbers` from the Live deck's viewer counts and a chat message counter
- [ ] 1.2 `read_chat` from the combined chat buffer (limit, since, platform), read only

## 2. Recordings
- [ ] 2.1 `list_recordings` from the clip library, with markers and their times

## 3. Pages
- [ ] 3.1 `reload_browser_sources` for every page source in the open setup

## 4. Settings backups
- [ ] 4.1 `settings.rs`: named backups in `backups/`, list, restore (backup of current first;
      refused while live or recording)
- [ ] 4.2 Settings → General: Back up, list, Restore
- [ ] 4.3 MCP tools; restore needs "Allow going live and stopping outputs"

## 5. Checks
- [ ] 5.1 Tests in `crates/estream-api/tests/mcp.rs`; no stream keys or tokens in any result
- [ ] 5.2 Real stream: viewers and chat match the Live deck
- [ ] 5.3 Docs (remote-control.md) and TESTING.md
