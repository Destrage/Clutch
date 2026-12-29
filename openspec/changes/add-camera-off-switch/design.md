# Design: Turn a camera off without deleting its source

## Decisions
- **A setting, not a new command.** `camera_off` (default `false`) in the camera's settings, changed through
  `SetSourceSettings`, so saving, undo and setups work as they do now.
- **By device.** Sources with the same camera share one reader. Turning off only one of them would leave the
  camera on, against what the switch says. One `Batch` therefore sets every source with that `device`.
- **A source that joins later.** A new source for a camera that is off, or one changed to that camera, takes
  over its off state. Otherwise adding it would turn the camera on.
- **Enforced where cameras are opened.** Settings can also come from the remote API or an edited setup file,
  where one source says off and its twin doesn't. The capture layer therefore keeps a camera closed for as
  long as any source in the setup turns it off, and the studio shows and switches it by the same rule.
- **Off is not Unavailable.** A new `SourceStatus::Off` keeps it out of health alerts and the preview notice,
  which are for faults. The check before going live lists it, because a forgotten switch is what viewers
  would miss.
- **Off shows nothing.** The last picture, the avatar and its face tracking are dropped at once.
- **Closing happens off the video thread.** On Windows, dropping the last user of a camera waits for its
  thread, which can be inside a read (one frame, or over 500 ms when the camera stalls). The switch is
  meant to be used live, so the source only signals the thread. This also covers deleting a camera source.
- **Off and on again quickly.** The new reader waits, on its own thread, until the old one has closed the
  device. Otherwise it could find the camera busy.
- **No opening by the settings panel.** Listing a camera's formats opens the device. While it is off, the
  panel shows the saved format, plus the others only if they are already known from this session.
- **Asking.** Pressing the switch is deliberate and never asks. Undo and redo can turn a camera on by
  surprise, so on air they use the same kind of question as turning an avatar off.
- **Logging.** "camera stopped" is written once the device is closed, not when it is asked to stop.

## Recording
- A camera that is off when a recording starts is handled like one without a picture: it isn't recorded and
  the message names it.
- One that is turned off while recorded keeps its file going without a picture, so the files still line up.

## Risks
- Every `match` on `SourceStatus` needs the new case; the remote API must report it as text that older
  clients can show.
- Some webcams keep their light on for a moment after closing. Check with a real one.
