# Change: Chat only while live, and no Chat page

## Why
The Chat page in the sidebar is for chatting while not live, and it doesn't get used: while live,
the Live deck already shows the chat, and when the stream is over there is nothing to keep up
with. Keeping chat running off air still costs something. Twitch and Kick chat connections stay
open, the platforms' chat pages stay loaded in browser pages, emote animations keep ticking, and
YouTube chat spends the shared daily API allowance (see `reduce-youtube-quota`). Clutch should read
chat only while it streams.

## What Changes
- **No Chat page:** Chat leaves the sidebar, and the page, its keyboard and pointer routing and
  its window state go. The chat panel stays on the Live deck, with the same tabs, reply box,
  platform pages, people list and chime.
- **Chat runs only while streaming:** the chat readers (Twitch, Kick, YouTube), the platform chat
  pages and emote animation start when a stream starts and stop when it ends. Off air Clutch keeps
  no chat connections or chat browser pages open. Sign-ins stay in the browser profile, so the
  platform pages come back already signed in.
- **What off air means for what uses chat:**
  - Chat overlays show nothing off air. A **Test** button in their settings adds a few sample
    lines (both platforms, an emote, a long name) so the style can be set without going live,
    the same as the Alerts Test button.
  - Stream event macros and channel numbers (followers, subscribers) work while live, as today;
    nothing reads events off air.
  - Recording without streaming reads no chat.
- **Cleanup:** code that only served chat off air goes: the Chat page layout in `app.slint`, the
  `chat-open` state and its page switching, the off-air branch in the app tick that kept
  readers running when no panel was shown, and chat panel sizing paths used only by the page.

## Impact
- Affected specs: studio-ui (Sections), overlays (Chat overlay test lines).
- Affected code: `apps/estream/ui/app.slint`, `sidebar.slint`, `chat.slint` (page-only parts),
  `apps/estream/src/app.rs` (tick: chat only while streaming; stop and unload on stream end),
  `chat.rs` (load and unload platform pages), `livechat/mod.rs` (stop readers), the chat overlay
  settings (Test).
- Works with `reduce-youtube-quota`: once chat runs only while streaming and the deck always shows
  it, that change's "chat only when something uses it" part (paused state, Read chat) is no longer
  needed.
- Settings and collections: nothing saved changes.
