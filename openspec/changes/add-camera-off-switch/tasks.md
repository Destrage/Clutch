# Tasks: add-camera-off-switch

## 1. Camera
- [x] 1.1 `SourceStatus::Off` and what alerts, the preview notice, Stats and the remote API do with it; tests
- [x] 1.2 `camera_off` on Windows and Linux: closes the device, drops the picture, avatar and tracking; tests
- [x] 1.3 Closing never blocks the video thread; turning on again waits for the old reader; tests
- [x] 1.4 Formats aren't read from a camera that is off
- [x] 1.5 Log line when a camera has stopped

## 2. App
- [x] 2.1 One undoable step for every source with the same camera; new sources take over the off state; tests
- [x] 2.2 Switch in the source's settings and menu, and the "Camera is off" mark in the source list
- [x] 2.3 Check before going live lists cameras that are off
- [x] 2.4 Question when undo or redo would turn a camera on while on air; tests
- [x] 2.5 Source recordings with a camera that is off at the start or turned off midway; tests

## 3. Finish
- [ ] 3.1 Tests and lints on Windows and Linux
- [ ] 3.2 Tried with a real webcam: its light goes out, another app can open it, off and on in quick succession,
      no dropped frames while recording
- [ ] 3.3 Documentation, testing guide and release notes
