# Tasks: add-clutch-pages

## 1. Serving page folders
- [ ] 1.1 Browser source `folder` setting (serde default) and Inspector folder picker
- [ ] 1.2 Overlay server route `/p/<token>/<source>/<path>`, confined to the folder; tests for `..`, absolute paths and links leading outside
- [ ] 1.3 `/clutch.js` page script (connect, reconnect, `Clutch.on`, `Clutch.info`, `Clutch.fields`)

## 2. Page fields
- [ ] 2.1 `clutch.json` parsing to `PropertySchema`, with an error line for a broken file
- [ ] 2.2 Inspector shows page fields (reuse the Alerts settings view); values saved under `fields`
- [ ] 2.3 Watch the folder; reload the schema when `clutch.json` changes
- [ ] 2.4 Push `fields` on connect and on change; keep `config` for built-in pages

## 3. Shared stream info
- [ ] 3.1 `Project.info` model with serde defaults and round-trip tests
- [ ] 3.2 `SetInfo`, `StartCountdown`, `StopCountdown` commands with undo
- [ ] 3.3 Fields tied to info read and write the shared value; Inspector marks them
- [ ] 3.4 Stream info section in the live panel (values, countdown start/stop buttons)
- [ ] 3.5 `game` defaults from the setup's stream details category
- [ ] 3.6 Push `info` to every page of the setup on change

## 4. Live state
- [ ] 4.1 On-air per item from the engine; `air` messages
- [ ] 4.2 `outputs` and `transition` messages
- [ ] 4.3 Browser host `set_rate`; "Slow down when off air" and "Reload when shown" options
- [ ] 4.4 Audio tap: lock-free ring from the mixer, FFT worker, `audio` messages only when asked; mixer benchmark shows no change with no page asking

## 5. Automation, API, text
- [ ] 5.1 Macro steps Set stream info, Start countdown, Reload browser source; trigger Countdown finished
- [ ] 5.2 obs-websocket vendor requests and MCP tools: get/set info, start/stop countdown, reload source
- [ ] 5.3 Text source placeholders with once-a-second redraw only when used

## 6. Check
- [ ] 6.1 Port the DestrageX pages to a folder with `clutch.json`; drop `config.js` and the precomputed spectrum
- [ ] 6.2 Two canvases show the same countdown and game after one edit
- [ ] 6.3 Old setups and pages open unchanged
