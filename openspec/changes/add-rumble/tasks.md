## 1. Check with a real account first
- [x] 1.1 Static key with a template: the stream appears on Rumble without opening Rumble Studio. When Clutch stops, Rumble shows it offline but keeps it open (still open after 10 minutes): going live again continues it, and after End Livestream on Rumble the next one is new
- [ ] 1.2 What happens with a static key and no template
- [ ] 1.3 Live Stream API: response while live and off air, message times and ids, and how often it can be read

## 2. Platform
- [x] 2.1 Rumble service: name, bitrates, key page, recognising its servers, with tests
- [x] 2.2 Existing custom destinations on a Rumble server offered as Rumble, keeping server and key
- [x] 2.3 Share link and Go Live box

## 3. Connecting
- [x] 3.1 Reading the Live Stream API link: only rumble.com over HTTPS, never logged, stored encrypted, with tests
- [x] 3.2 Connect Rumble steps in Settings → Stream, with the check of the link and Disconnect
- [x] 3.3 "Rumble isn't showing your stream" check after going live

## 4. Chat, events and numbers
- [x] 4.1 Chat reader: new messages only, no repeats, slower off air, with tests
- [x] 4.2 Rants, follows, subscriptions and gifts as stream events, none for older ones, with tests
- [x] 4.3 Viewers, followers, subscribers and likes
- [x] 4.4 Reply box leaves Rumble out and says why
- [x] 4.5 Message box off while only Rumble is read
- [x] 4.6 Note after ending a Rumble stream, with a button to its live streams page

## 5. Check
- [x] 5.1 `openspec validate add-rumble --strict`, clippy and the tests
- [x] 5.2 Against a local stand-in for the API, then a real stream with chat
- [ ] 5.3 Website: Rumble setup page
