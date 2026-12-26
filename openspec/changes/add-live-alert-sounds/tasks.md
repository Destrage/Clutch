## 1. Deciding when to play
- [x] 1.1 Connection changes to sounds: lost, back, stopped by an error; grouping and the 30-second limit, with tests
- [x] 1.2 Muted microphone: 30 seconds, once per mute, push to talk left out, with tests

## 2. Playing and settings
- [x] 2.1 Four built-in sounds made for Clutch, on the monitoring device
- [x] 2.2 Switches, volume and Play buttons; note when Desktop Audio captures the same device

## 3. Check
- [x] 3.1 `openspec validate add-live-alert-sounds --strict`, clippy and the app's tests
- [x] 3.2 Against a local test server: drop, recover, give up and end a stream, and leave a microphone muted (at zero volume; not judged by ear)
