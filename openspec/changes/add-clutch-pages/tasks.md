# Tasks: add-clutch-pages

## 1. Serving local pages
- [x] 1.1 Browser source "Serve through Clutch" setting (on by itself with a `clutch.json`), and the `browser::set_server` hook the app answers
- [x] 1.2 Overlay server route `/p/<token>/<source>/<path>`, confined to the page's folder; tests for `..`, encoded `..`, backslashes, absolute paths and other sources
- [x] 1.3 `/clutch.js` page script (connect, reconnect, `Clutch.on`, `Clutch.info`, `Clutch.fields`, `Clutch.remaining`)

## 2. Page fields
- [x] 2.1 `clutch.json` parsing to Inspector settings, with the error shown for a broken file
- [x] 2.2 Inspector shows page fields after the browser source's own; values saved as `field_<id>`
- [x] 2.3 `clutch.json` read again when it changes (modification time)
- [x] 2.4 Field values pushed on connect and on change (as `config`, which the script hands to `fields`)

## 3. Shared stream info
- [x] 3.1 `Project.info` model with serde defaults and round-trip tests
- [x] 3.2 `SetInfo` command with undo; edits of one value merge into one undo step
- [x] 3.3 Shared fields (`"info"`, and every countdown) read the setup's value and are edited in Stream info, not per page
- [x] 3.4 Stream info section in the live panel (values, countdown Start/Stop with minutes or a time)
- [x] 3.5 `game` shows the setup's saved category until set
- [x] 3.6 `info` sent to every page of the setup on change and on connect

## 4. Live state
- [x] 4.1 On air per browser source (canvas on-air scenes, groups included); `air` messages, at once on scene changes
- [x] 4.2 `outputs` and `transition` messages
- [x] 4.3 Browser host frame rate cap; "Slow down when off air" (after the transition, not while previewed) and "Reload when shown"
- [x] 4.4 Sound analysis: mixer sink into a lock-free ring, FFT worker, `audio` messages only while a page that asks is connected (no sink otherwise, so the mixer is unchanged)

## 5. Automation, API, text
- [x] 5.1 Macro steps Stream info, Start countdown, Stop countdown, Reload page; trigger Countdown ends (fires once, not for countdowns that ended long ago)
- [x] 5.2 Vendor requests (`GetStreamInfo`, `SetStreamInfo`, `StartCountdown`, `StopCountdown`, `ReloadBrowserSource`) and MCP tools (`get_stream_info`, `set_stream_info`, `start_countdown`, `stop_countdown`, `reload_browser_source`)
- [x] 5.3 Text source placeholders, redrawn only when what they show changes

## 6. Check
- [ ] 6.1 Port the DestrageX pages to `clutch.json` fields; drop `config.js` and the precomputed spectrum
- [ ] 6.2 Two canvases show the same countdown and game after one edit (in the app)
- [ ] 6.3 Old setups and pages open unchanged (in the app; covered by serde defaults and tests)
- [ ] 6.4 Look over the Stream info section, Inspector fields and macro editor in the app
