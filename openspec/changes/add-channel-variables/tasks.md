## 1. Channel values
- [x] 1.1 Channel stats poller: YouTube subscribers and live likes, Twitch followers and
      subscribers, Kick followers (off the UI thread; 60 s while live, once at start)
- [x] 1.2 Viewers from the existing Live deck counts
- [x] 1.3 Latest and session values from stream events; session reset on stream start
- [x] 1.4 Tests: parsing each platform's count response; session reset

## 2. Variables
- [x] 2.1 Read-only Channel variables usable in text, pages and conditions
- [x] 2.2 Channel group on the Variables page and Studio panel, with last-updated time
- [ ] 2.3 Number variable following a channel variable with an offset (goals)
      (left for a follow-up: needs its own settings on the Variables page and updates that
      stay out of undo; text and pages already read the counts directly)
- [x] 2.4 Read-only in MCP `list_variables` and obs-websocket; setting refused

## 3. Trigger
- [x] 3.1 `Trigger::StreamEvent { kind, platform, min_amount }` (serde, older files load)
- [x] 3.2 Trigger editor row; `event.*` values while the macro runs
- [x] 3.3 Tests: matching by kind, platform and amount

## 4. Checks
- [ ] 4.1 Real stream: follower count and latest follower update on a test follow
      (checked so far: the real YouTube subscriber count at start, and setting one is refused)
- [ ] 4.2 Docs (variables.md, automation.md) and TESTING.md
