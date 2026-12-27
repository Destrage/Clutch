## 1. Check with a real account first
- [ ] 1.1 Static key with a template: the stream appears and ends on Rumble without opening Rumble Studio
- [ ] 1.2 What happens with a static key and no template
- [ ] 1.3 Live Stream API: response while live and off air, message times and ids, and how often it can be read

## 2. Platform
- [ ] 2.1 Rumble service: name, bitrates, key page, recognising its servers, with tests
- [ ] 2.2 Existing custom destinations on a Rumble server offered as Rumble, keeping server and key
- [ ] 2.3 Share link and Go Live box

## 3. Connecting
- [ ] 3.1 Reading the Live Stream API link: only rumble.com over HTTPS, never logged, stored encrypted, with tests
- [ ] 3.2 Connect Rumble steps in Settings → Stream, with the check of the link and Disconnect
- [ ] 3.3 "Rumble isn't showing your stream" check after going live

## 4. Chat, events and numbers
- [ ] 4.1 Chat reader: new messages only, no repeats, slower off air, with tests
- [ ] 4.2 Rants, follows, subscriptions and gifts as stream events, none for older ones, with tests
- [ ] 4.3 Viewers, followers, subscribers and likes
- [ ] 4.4 Reply box leaves Rumble out and says why

## 5. Check
- [ ] 5.1 `openspec validate add-rumble --strict`, clippy and the tests
- [ ] 5.2 Against a local stand-in for the API, then a real stream with chat
- [ ] 5.3 Website: Rumble setup page
