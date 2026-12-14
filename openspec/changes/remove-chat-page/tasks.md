## 1. Remove the page
- [ ] 1.1 Sidebar: no Chat item; `app.slint`: no Chat page, `chat-open`, or page switching to it
- [ ] 1.2 Remove what only the page used (sizing, focus and key routing paths in `chat.slint` and
  `app.rs`); the deck's chat panel works as before

## 2. Chat only while streaming
- [ ] 2.1 Start the chat readers, platform chat pages and emote animation when a stream starts;
  stop them and unload the pages when it ends
- [ ] 2.2 App tick: drop the off-air branch that kept readers running with no panel on screen
- [ ] 2.3 Tests: no reader or chat page off air; they start with the stream and stop after it

## 3. Chat overlay Test
- [ ] 3.1 Test button in the Chat overlay settings: a few sample lines (two platforms, an emote,
  a long name) that fade like real ones

## 4. Docs
- [ ] 4.1 Website chat page and TESTING.md steps; studio-ui purpose line without Chat (on archive)
