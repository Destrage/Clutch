# Change: Live numbers, chat, recordings and settings backups over MCP

## Why
A channel assistant working through Clutch's MCP can't see how many people are watching on each
platform, read the chat to spot questions and clip-worthy moments, find the recordings and markers
from a stream to cut Shorts from, or keep a backup of the settings before changing them. Each of
these already exists in the app (Live deck numbers, combined chat, clip library, the settings
file); MCP just can't reach them.

## What Changes
- **`get_live_numbers`:** per platform while live: concurrent viewers (as the Live deck shows
  them) and chat messages seen since the stream started.
- **`read_chat`:** the most recent chat messages from the combined chat (platform, author, text,
  time, and event lines such as follows), up to 200, optionally since a given time or for one
  platform. Read only: MCP can't send chat or moderate.
- **`list_recordings`:** recent recordings and clips from the clip library: file path, length,
  start time, setup, and markers with their time in the file (manual markers from `add_marker` and
  game events).
- **`reload_browser_sources`:** reload every page source in the open setup (the existing
  `reload_browser_source` does one).
- **Settings backups (`backup_settings`, `list_settings_backups`, `restore_settings_backup`):** a
  named copy of Clutch's settings (destinations, stream details, hotkeys; stream keys stay
  encrypted as they are on disk) in a `backups/` folder, a list of them, and restoring one. Restoring
  is refused while live or recording, needs the user's permission to change outputs, and makes a
  backup of the current settings first. The same three actions are offered in Settings → Updates.
- **Privacy:** chat text and author names leave Clutch only to the local MCP client the user
  connected; nothing is stored beyond what the chat panel keeps.

## Impact
- Affected specs: remote-api (MCP tools), and settings (backups in the UI).
- Affected code: `crates/estream-api` (`mcp/tools.rs`, `studio.rs`), `apps/estream` (`app.rs`
  Studio implementation, `livechat` buffer access, clip library listing, `settings.rs` backups,
  Settings → Updates UI).
- Not in this change: the page sources that stay black after switching setups. That's a bug; it's
  fixed on its own (`fix-pages-after-setup-switch`), not by a reload tool.
