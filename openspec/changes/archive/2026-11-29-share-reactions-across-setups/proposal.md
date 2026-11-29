# Change: Reactions shared across setups

## Why
Pads were saved inside each setup, so a reaction made in "General" was missing in "Apex".
Meme sounds and clips are rarely tied to one game: they should be set up once and be there in
every setup. A few still belong to one game (callouts for one title), so a page can be kept to
its setup.

The same release also fixes what made pads hard to use: the editor covered the canvas, MP4
videos never showed, and "Soundboard" undersold pads that show pictures and videos.

## What Changes
- **Shared by default:** pages of pads are kept in one file of their own
  (`reactions.json` next to the setups' folder) and appear in every setup. Editing, undo and
  the Stop all hotkey work as before.
- **Only in this setup:** a page can be switched to "Only in this setup" in the editor. It is
  then saved with that setup and shows only there. Switching it off makes it shared again.
- **First start after updating:** the pages of every existing setup become shared. Pages with
  the same name are merged (pads already there are not added twice); the first Stop all
  hotkey found is kept.
- **Name:** the soundboard is called "Reactions" in the app. obs-websocket hotkey and vendor
  request names and MCP tool ids are unchanged.
- **Editor:** a panel at the right edge below the top bar, without a scrim, so the canvas and
  studio stay visible and usable while pads are tried.
- **Videos:** MP4 visuals are converted once in the background to a silent WebM in the local
  cache, since the embedded browser can't decode H.264; the effects page is sent the copy.

## Impact
- Affected specs: soundboard
- Affected code: `estream-project` (page flag, shared file), `apps/estream` (load/save of the
  shared pages, editor, rename), `estream-media` (WebM conversion)
- Setup files keep a copy of the shared pages; it is replaced by the shared file when a setup
  opens, so older Clutch versions still open the setup with its pads.
