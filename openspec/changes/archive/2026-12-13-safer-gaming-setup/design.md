# Design: safer-gaming-setup

## Why mute Desktop Audio instead of leaving Discord out of it
Windows process loopback can capture one process tree, or everything except one process. Desktop
audio already uses the "everything except" form to leave out the process a Game capture or
Application audio source captures (`capture_audio.rs`, `desktop_audio_doubles`). It can leave out
only one program, so "everything except the game and Discord" is not possible. Keeping voice chat
off the stream therefore needs Desktop Audio off, with the game's sound coming from the Game
capture itself.

Desktop Audio stays in the setup, muted, rather than being left out: unmuting it is one
double-click on its knob, and a user who wants music or alerts from other apps finds it where they
expect it.

Trade-off: the game is silent on stream until the capture latches onto it (fullscreen or
borderless). A game sitting at its menu in a normal window is not heard. The wizard row says
"whenever one is fullscreen or borderless" for that reason.

## Why hide the Screen capture instead of removing it
The Screen capture is the fallback for games the auto Game capture can't latch onto. Keeping it
hidden leaves that fallback one eye-click away, and costs nothing: hidden items are not rendered
and raise no unavailable-source alert. Showing an empty canvas until a game is captured is the
safe default. The preview notice explains the empty canvas.

Linux and macOS have no Game capture in this scene: the Screen capture is the game there, so it
stays visible.

## The preview notice
`sample_health` already computes `program_problems()` (visible items in the program scene whose
source is unavailable) once per health sample, for the health indicator and Stats. The notice
reuses that list: `"{name}: {reason}"` for the first problem, plus `" and N more"`. A new
`preview-notice` string on the window carries it; empty hides the pill.

The pill sits at the bottom centre of the stage, inside the preview, in the warning colour, and
does not take clicks (the preview's own pointer handling stays as it is). In studio mode it
describes the program scene, the one viewers see, which matches the alerts.
