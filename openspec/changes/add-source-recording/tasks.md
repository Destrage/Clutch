# Tasks: add-source-recording

## 1. Engine
- [ ] 1.1 Source outputs in the view state: one source fitted to a fixed size, without preview, project entry or undo
- [ ] 1.2 Direct path at the source's own size without filters; test that nothing is composited
- [ ] 1.3 Tests: hidden source, source with filters, size change while recording, lost device, transparent source
- [ ] 1.4 Rate reported by cameras and media files; half rate when that is enough
- [ ] 1.5 Mixer tap for one source, after its volume and mute, on or off the canvas

## 2. Recording
- [ ] 2.1 Encoder sessions for a source output; own sound first, then the full mix
- [ ] 2.2 Recording of a source: start, stop, file name, remux, at most four
- [ ] 2.3 Record starts and stops marked sources; common start time; test that files line up to within one frame
- [ ] 2.4 A source that can't start doesn't stop the normal recording; deleting a source finishes its file
- [ ] 2.5 Size, frame rate and background settings

## 3. Load
- [ ] 3.1 Source recordings in the encoding load, with tests next to streams and several canvases
- [ ] 3.2 Warning when starting one that may not fit; overload advice names it

## 4. Studio
- [ ] 4.1 Right-click menu for sources with Record this source and Record with every recording
- [ ] 4.2 Both in the inspector; red dot and time on a source being recorded; two-step stop
- [ ] 4.3 "Record with every recording" saved with the source and undoable
- [ ] 4.4 Settings → Recording: size, frame rate and background for source recordings
- [ ] 4.5 Clips page shows the files under Recordings with the source's name; disk space alert counts them
- [ ] 4.6 Question before turning an avatar off while that camera is recorded

## 5. Check
- [ ] 5.1 Tests and lints on Windows and Linux
- [ ] 5.2 Measured cost: canvas recording, plus webcam, plus gameplay, against the same with an extra canvas
- [ ] 5.3 In the app with a game running: camera with and without avatar, game capture, several canvases, a stream
- [ ] 5.4 Documentation, testing guide and release notes
