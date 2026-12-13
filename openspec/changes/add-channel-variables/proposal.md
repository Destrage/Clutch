# Change: Channel numbers and events as variables and triggers

## Why
Streamers want to show and react to their channel live: a follower goal bar, the latest
subscriber's name, the like count on the YouTube live, a scene or sound when someone raids. Clutch
already gets follows, subs, gifts, bits, raids and Super Chats into the chat panel
(`add-stream-events`) and viewer counts into the Live deck, but none of it reaches variables, text
sources or macros, so it can't be put on the stream or acted on.

## What Changes
- **Channel variables:** a read-only **Channel** group on the Variables page and in the Studio
  Variables panel, kept up to date by Clutch and usable anywhere variables are (text sources, pages,
  macro conditions):
  - Viewers: `viewers.youtube`, `viewers.twitch`, `viewers.kick`, `viewers.total` (from the counts
    the Live deck already reads).
  - Audience: `followers.twitch`, `followers.kick` and `subscribers.youtube` (where the platform's
    API gives it; YouTube rounds subscriber counts to 3 significant figures), and
    `subscribers.twitch` (with the existing `channel:read:subscriptions` permission).
  - The YouTube live: `likes.youtube` (the live video's like count).
  - Latest: `latest.follower`, `latest.subscriber`, `latest.gifter`, `latest.cheer`,
    `latest.raider`, `latest.superchat` (name, and `….amount` where there is one), across
    platforms, from the stream events.
  - This stream: `session.follows`, `session.subs`, `session.gifts`, `session.bits`,
    `session.raids`, reset when a stream starts.
- **Updates:** counts are polled while live (viewers every 30 s as now; followers, subscribers and
  likes every 60 s, about 1 YouTube API unit per call), and once when Clutch starts if an account is
  connected. Latest and session values change the moment the event arrives. Offline, values keep
  their last number and the panel says when each was last updated.
- **Stream event trigger:** a new macro trigger **Stream event** with the kind (follow, sub, resub,
  gifted subs, bits, raid, Super Chat/Kicks), optional platform and optional minimum amount ("raid
  of 10 or more"). While its macro runs, `event.name`, `event.amount`, `event.months`,
  `event.platform` and `event.message` hold that event's values.
- **Goal helper:** a number variable can follow a channel variable with an offset (for example
  "follows toward 1,000 = followers.twitch"), so the existing progress-bar templates can show goals.
- **Remote:** channel variables are listed by MCP `list_variables` and the obs-websocket
  `GetVariables` vendor request, marked read-only; setting one is refused.

## Impact
- Affected specs: automation (triggers, variables).
- Affected code: `crates/estream-project` (`automation.rs` trigger, channel variable names),
  `apps/estream` (`variables_ui.rs`, channel stats poller next to `viewers.rs`, `livechat` events
  into variables and triggers, `youtube.rs`/`twitch.rs`/`kick.rs` count requests), UI
  (`automation.slint`, Studio Variables panel), `crates/estream-api` (read-only marking).
- No new sign-in permissions: Twitch and Kick use the ones from `add-stream-events`; YouTube's
  `youtube.force-ssl` covers channel and video statistics.
- YouTube quota: about 60 units an hour while live for subscribers and likes, of 10,000 a day.
