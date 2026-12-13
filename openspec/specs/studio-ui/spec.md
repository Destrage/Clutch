# studio-ui Specification

## Purpose
The layout of the studio window: the Stage for building scenes, the Live deck while
streaming, and the sidebar sections (Studio, Clips, Montages, Chat).

## Requirements

### Requirement: Live deck
While streaming, the studio SHALL show the Live deck: stream time, viewers, connection health,
the program picture with a clip button, scene buttons with their shortcuts, and sound faders.

#### Scenario: Going live
- **WHEN** a stream starts
- **THEN** the studio switches to the Live deck

#### Scenario: Ending the stream
- **WHEN** the stream ends
- **THEN** the studio switches back to the Stage

#### Scenario: Editing while live
- **WHEN** the user clicks Edit layout while live
- **THEN** the Stage is shown and the stream continues

### Requirement: Stage
When not live, the studio SHALL show the preview as the main element, the scenes as a strip of
thumbnail cards, the current scene's layers and the selected item's settings over the preview,
and sound as mute buttons with level meters.

#### Scenario: Switching scenes
- **WHEN** the user clicks a scene card
- **THEN** that scene becomes active and its card is highlighted

### Requirement: Sections
The app SHALL have a sidebar with Studio, Clips, Montages and Chat, and the Clips and Montages
sections SHALL be pages rather than dialogs.

#### Scenario: Opening Clips
- **WHEN** the user clicks Clips in the sidebar
- **THEN** the clips page replaces the studio in the main area, and Studio returns to it

### Requirement: Setups
The studio SHALL let users keep several setups (scene collections) and manage them from a menu on
the setup name in the top bar: switch, create (through the first-run flow), rename, duplicate and
delete.

#### Scenario: Switching setups
- **WHEN** the user picks another setup from the menu while not streaming or recording
- **THEN** the current setup is saved and the chosen one opens

#### Scenario: Switching while live
- **WHEN** the user picks another setup while streaming or recording
- **THEN** nothing changes and a message asks them to stop first

#### Scenario: New setup
- **WHEN** the user chooses New setup and enters a name
- **THEN** the first-run setup opens for that setup, and Cancel returns to the previous setup

#### Scenario: Deleting a setup
- **WHEN** the user deletes the open setup and confirms
- **THEN** its file is removed and another setup opens
- **AND** Delete is not offered when only one setup exists

### Requirement: Preview viewport scroll panning
The canvas preview SHALL NOT pan when the mouse wheel is scrolled unless preview scroll panning is
explicitly enabled in Settings. Middle mouse button drag and Space plus left mouse button drag
SHALL pan the preview regardless of the setting.

#### Scenario: Mouse wheel scrolled with default settings
- **WHEN** the user scrolls the mouse wheel over the canvas preview and scroll panning is disabled
- **THEN** the preview position does not pan

#### Scenario: Middle mouse button dragged
- **WHEN** the user presses and drags the middle mouse button over the preview
- **THEN** the preview pans following the mouse movement

### Requirement: Settings Survive Version Changes
When the settings file contains entries this version can't read, Clutch SHALL keep every other
setting, drop only those entries, and first save a copy of the original file next to it as
`settings.invalid-<date>-<time>.json`. A file that can't be read at all SHALL be copied the same
way before defaults are used.

#### Scenario: Older build meets a newer integration
- **WHEN** the settings list a game integration this build doesn't know
- **THEN** that integration is left out, the destinations, stream keys and account logins are kept, and the original file is copied to `settings.invalid-…json`

#### Scenario: Damaged file
- **WHEN** the settings file isn't valid JSON
- **THEN** Clutch starts with default settings and the damaged file is kept as `settings.invalid-…json`

### Requirement: Inspector categories
The inspector SHALL show the selection's settings in tabs by category: Source, Layout, Look
and Sound, each shown only when it applies to the selection. Within a tab, settings SHALL be
grouped in panels that the user can fold and unfold. The chosen tab and the folded panels
SHALL be kept when the selection changes and when the app restarts.

#### Scenario: A camera with a microphone
- **WHEN** the user selects a camera source that has sound
- **THEN** the inspector shows the Source, Layout, Look and Sound tabs

#### Scenario: A sound only
- **WHEN** the user selects a desktop audio source
- **THEN** the inspector shows no Layout or Look tab

#### Scenario: Keeping the tab
- **WHEN** the user picks the Sound tab on one source and then selects another source with sound
- **THEN** the Sound tab is shown for the new source

#### Scenario: Folding a panel
- **WHEN** the user clicks the Crop panel's header, then restarts the app and selects an item
- **THEN** the Crop panel is folded

### Requirement: Value sliders
Bounded numeric settings in the inspector SHALL be edited with value sliders that show the
name, the value and a bar filled to the value. Dragging SHALL change the value without jumping
to the pointer, a click without dragging SHALL allow typing an exact value, and arrow keys
SHALL step it. Each drag SHALL be one undo step.

#### Scenario: Dragging the volume
- **WHEN** the user drags the volume slider of a microphone to the left and releases it
- **THEN** the volume goes down while dragging and one Ctrl+Z restores it

#### Scenario: Typing a value
- **WHEN** the user clicks a filter's Threshold slider without dragging, types -20 and presses Enter
- **THEN** the threshold becomes -20 dB

#### Scenario: Large ranges stay numbers
- **WHEN** the user selects a browser source
- **THEN** its width and height are number fields and its frame rate is a slider

### Requirement: Color picker
Every color setting in the inspector, dialogs and settings SHALL open the same color picker. The
picker SHALL have a hue ring, a saturation and brightness square, an opacity slider, hex and
RGB fields, the preset swatches, the 12 most recently picked colors, and one eyedropper button.
Changes SHALL show live while dragging, and one picker session SHALL be one undo step.

#### Scenario: Picking with the wheel
- **WHEN** the user opens a Color source's color, drags around the hue ring and in the square,
  then closes the picker
- **THEN** the source's color follows the pointer while dragging, and one Ctrl+Z restores the
  color it had before the picker opened

#### Scenario: Recent colors
- **WHEN** the user picks a color for one source and then opens the picker for another
- **THEN** the first color is listed under recent colors

#### Scenario: Transparency without typing
- **WHEN** the user drags the opacity slider to 50%
- **THEN** the hex field shows the color with alpha `80`

### Requirement: Eyedropper
After the color picker's eyedropper is clicked, the next click SHALL pick the color under the
pointer: anywhere on screen where the platform supports it, otherwise in the Preview. Esc or a
right click SHALL cancel and restore the color.

#### Scenario: Matching the game's color
- **WHEN** the user clicks the eyedropper and then clicks a pixel of the game in the Preview
- **THEN** the color becomes that pixel's color

#### Scenario: Picking from another window
- **WHEN** on Windows the user clicks the eyedropper and then clicks a point in another app's
  window
- **THEN** the color becomes the color shown at that point, and the app does not get the click

#### Scenario: Cancel picking
- **WHEN** the user clicks the eyedropper, moves over other colors and presses Esc
- **THEN** the color is the one it was before the eyedropper was clicked

### Requirement: Removing sounds from the mixer
Each mixer strip and the sound settings panel SHALL offer Remove. For a source heard in all
scenes, Remove SHALL remove the source. For a source placed in the current scene, Remove SHALL
remove it from that scene the same way deleting it from the source list does. Remove SHALL be
undoable.

#### Scenario: Removing Desktop Audio
- **WHEN** the user right-clicks the Desktop Audio strip, which is heard in all scenes, and picks
  Remove
- **THEN** Desktop Audio is removed from the mixer and from every scene's mix, a message says
  Ctrl+Z undoes it, and Ctrl+Z brings it back with its volume and filters

#### Scenario: Adding it back later
- **WHEN** the user has removed Desktop Audio and later clicks "Add audio source" in the mixer
  and picks Desktop audio
- **THEN** a new Desktop audio source is added and heard

### Requirement: Mask Editing on the Preview
With an item selected, "Edit mask" SHALL let the user draw rectangles, ellipses, polygons and
freehand shapes on the preview, and move, resize and reshape them with handles and points. The
outside of the mask SHALL be dimmed in the preview while editing.

#### Scenario: Draw a polygon cut
- **WHEN** the user edits the mask of a game capture, picks Polygon and Cut, clicks four points and closes the shape
- **THEN** that area of the game becomes transparent

### Requirement: Mask Panel
The item inspector SHALL have a Mask panel listing the shapes with keep/cut, feather, reorder and
delete, invert, on/off, the shape presets, an Effects section (border, glow, shadow) and effect
styles. The panel and tools SHALL be usable from the keyboard and labelled for screen readers.

#### Scenario: Neon glow style
- **WHEN** the user picks the Neon glow style on a masked item
- **THEN** the item gets a bright outside glow and the Effects section shows its color and size

#### Scenario: Rounded camera preset
- **WHEN** the user picks Rounded corners on a camera item and sets the radius to 40 px
- **THEN** the camera is drawn with 40 px rounded corners

### Requirement: Move Settings in Transition Settings
The scene transition settings SHALL offer "Move matching items" with its ease curve (Smooth,
Spring, Linear) and a curved path option, available for every transition kind except Cut.

#### Scenario: Turning moves on
- **WHEN** the user turns on "Move matching items" and switches scenes
- **THEN** items in both scenes move to their new places, and the change can be undone

### Requirement: Item Transitions Panel
The item inspector SHALL have a Transitions panel with the item's show and hide animations (kind,
direction where it applies, duration, ease) and "Move between scenes". All controls SHALL be
reachable by keyboard and have screen-reader labels.

#### Scenario: Setting a hide animation
- **WHEN** the user picks Pop as the hide animation and then hides the item with its eye button
- **THEN** the item pops out, and the setting can be undone

### Requirement: Settings That Depend on a Switch
A source setting that only matters while one of the source's switches is on SHALL be shown only
while that switch is on.

#### Scenario: Text outline
- **WHEN** a Text source has Outline off
- **THEN** the inspector doesn't show Outline color and Outline width, and turning Outline on
  shows them

### Requirement: Preview Beside Its Panels
With the scene items panel or the inspector open, the canvas SHALL be fitted into the preview
space they leave free, as long as the canvas keeps at least half of the preview's width;
otherwise it is fitted to the whole preview as before.

#### Scenario: Inspector open
- **WHEN** an item is selected on a wide window
- **THEN** no part of the canvas is under the inspector or the scene items panel

### Requirement: Stable Lists
Lists whose rows hold controls SHALL keep their rows when the app refreshes for an unrelated
change, so an open dropdown or a slider being dragged in a row is not interrupted.

#### Scenario: Remote change while a dropdown is open
- **WHEN** a filter row's dropdown is open and the remote API renames a scene
- **THEN** the dropdown stays open and Clutch keeps running

### Requirement: Transition Card Shows Moves
The transition card under the scenes SHALL say when "Move matching items" is on.

#### Scenario: Moves on
- **WHEN** the transition is a 700 ms Fade with moves on
- **THEN** the card reads Fade, 700 ms and that items move

### Requirement: Readable Text
Every text color in the studio's dark and light themes SHALL have a contrast ratio of at least
4.5:1 against every surface color of the same theme, including secondary and hint text. No text
SHALL use a fixed font size outside the theme's size tokens.

#### Scenario: Hint text on a raised control
- **WHEN** hint text is drawn on the most raised surface of the dark theme
- **THEN** its contrast ratio is at least 4.5:1

#### Scenario: Light theme
- **WHEN** the user switches to the light theme
- **THEN** secondary and hint text also reach at least 4.5:1 on every light surface

### Requirement: Text Size Setting
Settings → Appearance SHALL offer a text size of Small (90%), Default, Large (115%), Larger
(130%) or Largest (150%). The choice SHALL apply to all studio text at once, without a restart,
and SHALL be remembered. Controls that hold text SHALL grow with it, so no text is clipped at
any size. Text size SHALL multiply with the interface zoom.

#### Scenario: Larger text
- **WHEN** the user picks Larger
- **THEN** all text in the studio is drawn 30% larger right away, labels in the deck, sidebar,
  inspector and settings are not cut off, and the choice is still set after a restart

#### Scenario: Largest with zoom
- **WHEN** the user picks Largest with a 200% interface zoom
- **THEN** text is drawn at three times its default size and no label in the deck, sidebar,
  inspector or settings is cut off

#### Scenario: Unknown value in settings
- **WHEN** the settings file holds a text size the version doesn't know
- **THEN** Default is used and the other settings load normally

### Requirement: Interface Zoom
Settings → Appearance SHALL offer an interface zoom of 100%, 125%, 150%, 175% or 200% that
scales the whole studio (text, icons, controls, spacing, popups and dialogs) on top of the
operating system's display scaling. It SHALL apply without a restart, SHALL be remembered, and
SHALL be adjustable with Ctrl+Shift+=, Ctrl+Shift+- and Ctrl+Shift+0. A level that would make
the studio smaller than its minimum layout on the current monitor SHALL NOT be selectable.

#### Scenario: Zoom in
- **WHEN** the user picks 150%
- **THEN** every control, icon and text in the studio is drawn 50% larger right away, and
  150% is still set after a restart

#### Scenario: Preview keeps real pixels
- **WHEN** the zoom is 200% and the user chooses the preview's 100%
- **THEN** one canvas pixel is drawn on one screen pixel

#### Scenario: Level doesn't fit
- **WHEN** the window is on a 1920×1080 monitor at 100% display scaling
- **THEN** 175% and 200% are disabled and say the screen is too small for them

#### Scenario: Moving to a smaller monitor
- **WHEN** the window moves from a 4K monitor at 200% zoom to a monitor where 200% doesn't fit
- **THEN** the zoom steps down to the largest level that fits and a toast says so

### Requirement: Narrow Window Layout
The studio SHALL stay usable at its minimum logical size (980 × 620) at every interface zoom
and text size. When the window is too narrow for the top bar's labels, the top bar SHALL show
icons with tooltips instead of labels, keeping Go Live labelled. A dialog taller than the
window SHALL be limited to the window's height and its content SHALL scroll, with a scroll
indicator.

#### Scenario: Go Live stays reachable
- **WHEN** the window is 1000 logical pixels wide (for example 150% zoom on a 1500-pixel-wide window)
- **THEN** every top-bar control is visible, Studio mode, Record and search show as icons, and Go Live keeps its label

#### Scenario: Tall dialog in a short window
- **WHEN** the first-run wizard opens in a window shorter than the wizard
- **THEN** the wizard fits the window with a margin, a scroll indicator shows, and the wheel scrolls to Get started

### Requirement: On-air state on the Live deck
The Live deck SHALL show the stream's state as Connecting, Live or Reconnecting (with the
reconnect attempt), each with its own word, mark and colour, and SHALL show "LIVE" only while
the stream is live. While the Stage is shown during a stream, the top bar SHALL show the same
state in an element that can't be clicked, separate from the button that ends the stream.

#### Scenario: Connecting
- **WHEN** the user goes live and the destination has not connected yet
- **THEN** the deck shows CONNECTING in amber with a ring mark, and nowhere says LIVE

#### Scenario: Reconnecting
- **WHEN** a live stream loses its connection and starts its second reconnect attempt
- **THEN** the deck shows RECONNECTING with attempt 2 in amber, and the top-bar button still
  reads End stream

### Requirement: Stream health on the Live deck
The Live deck SHALL show the total bitrate and dropped-frame percentage next to the on-air state.
When any destination is congested or failing, the deck SHALL show a filled warning in amber or red
that names the worst destination and its dropped-frame percentage. Clicking the readout or the
warning SHALL open Stats.

#### Scenario: Congested destination
- **WHEN** Twitch is dropping 4.2% of frames while YouTube is healthy
- **THEN** the deck shows a filled amber warning reading "Twitch · 4.2% dropped"

#### Scenario: Opening Stats
- **WHEN** the user clicks the warning
- **THEN** the Stats window opens

### Requirement: State not shown by colour alone
Platform chips, destination rows and stream status dots SHALL mark each state with a distinct
shape as well as a colour, and platform chips SHALL show the state's word for every state other
than live.

#### Scenario: Two platforms in different states
- **WHEN** one platform is connecting and another is reconnecting
- **THEN** their chips show different marks and the words "connecting" and "reconnecting"

### Requirement: Microphone state on the Live deck
When the program mix has at least one microphone, the Live deck SHALL show whether the
microphones are on, muted or partly muted. Clicking it, or running the "audio.mics.toggle"
action, SHALL mute every microphone if any is on, and otherwise unmute them all, as one undo step.
It SHALL show the hotkey bound to that action, if there is one.

#### Scenario: Muting from the deck
- **WHEN** the user clicks MIC ON on the deck with one microphone in the mix
- **THEN** the microphone is muted and the deck shows MIC MUTED

#### Scenario: Partly muted
- **WHEN** one of two microphones is muted and the user presses the hotkey bound to
  audio.mics.toggle
- **THEN** both microphones are muted

### Requirement: No accidental volume changes on the Live deck
On the Live deck, the mouse wheel SHALL change a sound knob's volume only while Ctrl is held.

#### Scenario: Scrolling past a knob
- **WHEN** the user scrolls the wheel over the microphone knob on the Live deck without Ctrl
- **THEN** the microphone's volume does not change

#### Scenario: Ctrl and the wheel
- **WHEN** the user holds Ctrl and scrolls up over the knob
- **THEN** the volume rises

### Requirement: Remove kept apart from Mute in the mixer
Mixer rows SHALL offer Remove in the row's menu, not as a button next to Mute.

#### Scenario: Removing from the mixer
- **WHEN** the user opens a mixer row's menu and picks Remove
- **THEN** the source is removed as before, and Ctrl+Z undoes it

### Requirement: Live deck in narrow windows
When the window is too narrow for the deck's top bar, the deck SHALL show its secondary buttons
as icons and fold the platform chips into one summary. The on-air state, the microphone state and
End stream SHALL keep their full size.

#### Scenario: Three platforms at 1000 px
- **WHEN** the window is 1000 px wide while streaming to three platforms
- **THEN** End stream is fully visible and clickable, and one chip summarises the platforms

### Requirement: Settings as a page
Settings SHALL open as a page beside the sidebar that fills the window, like Clips and Automation,
and the sidebar SHALL show Settings as the current section. Leaving Settings with Esc, Done or
another section SHALL return to that section, or to the studio (the Live deck while live).

#### Scenario: Opening from the top bar
- **WHEN** the user clicks the gear in the top bar
- **THEN** Settings replaces the studio beside the sidebar, and the sidebar highlights Settings

#### Scenario: Leaving while live
- **WHEN** the user presses Esc on the Settings page while streaming
- **THEN** the Live deck is shown

### Requirement: Readable setting rows
Each setting SHALL show its label, then its control, then its hint, at a content width capped for
reading, so hints don't wrap into a narrow column. Settings that are only a switch SHALL show the
label and switch on one line with the hint below.

#### Scenario: A long hint
- **WHEN** the user opens a YouTube destination on the Stream page in a 1920 × 1080 window
- **THEN** the YouTube feed hint is shown under its dropdown in at most two lines

### Requirement: Stream page panes
On a wide Settings page, the Stream page SHALL show the destinations and connected accounts on the
left and the selected destination's editor on the right. On a narrow page it SHALL show the list
above the editor.

#### Scenario: Wide window
- **WHEN** the Settings page is 1400 px wide and the user selects YouTube Vertical
- **THEN** the destination list stays on the left and YouTube Vertical's settings show on the
  right

#### Scenario: Narrow window
- **WHEN** the window is at its 980 px minimum width
- **THEN** the destination list is shown above the editor

### Requirement: Live state on the Settings page
While streaming or recording, the Settings page SHALL show the stream's state and time and the
recording time, with a button back to the Live deck.

#### Scenario: Changing a setting while live
- **WHEN** the user opens Settings while live
- **THEN** a strip at the top shows the stream as live with its time, and Back to Live deck
  returns to the deck

### Requirement: Scene buttons that scale
Scene buttons on the Live deck SHALL keep a minimum width, wrap to more rows when they don't fit,
and scroll past two rows. Scenes 10 to 18 SHALL have Shift+F1 to Shift+F9.

#### Scenario: Twelve scenes
- **WHEN** a setup has 12 scenes and the deck is 1280 px wide
- **THEN** every scene button shows a readable name, and the 11th scene is labelled ⇧F2

### Requirement: Scene keys that say where they work
The Live deck SHALL say that its scene keys work while Clutch is in front, and SHALL offer to set
game hotkeys. That SHALL create a macro per scene with a hotkey trigger and a Switch scene step,
and open Automation. A scene button SHALL show the scene's global hotkey when a macro binds one.

#### Scenario: Setting game hotkeys
- **WHEN** the user clicks Set game hotkeys… on the deck
- **THEN** Automation opens with a "Switch to <scene>" macro for each scene, ready for a key

#### Scenario: A bound key
- **WHEN** the macro "Switch to Live" has the hotkey Ctrl+Alt+1
- **THEN** the Live scene button on the deck shows Ctrl+Alt+1

### Requirement: Missing sources on the Live deck
When a visible item in the program scene becomes unavailable while live, the Live deck SHALL show
a warning that names it, and clicking the warning SHALL open Edit layout with that item
selected, so its settings and the problem are shown.
Mixer rows SHALL show a source's problem as a warning icon with the reason in its tooltip.

#### Scenario: Camera unplugged
- **WHEN** the webcam is unplugged during a stream
- **THEN** the deck shows "Webcam unavailable", and clicking it opens Edit layout with the webcam
  selected

### Requirement: Readable meters and faders
Level meters SHALL show ticks at -40, -20, -10 and -3 dB and a clip marker that lights when a peak
reaches 0 dB and stays lit until clicked. Mixer faders SHALL accept pointer input across a 20 px
tall area.

#### Scenario: Clipping
- **WHEN** the microphone peaks at 0 dB once
- **THEN** its CLIP marker stays lit until the user clicks it

### Requirement: Clip button matches the clip buffer
While the clip buffer is off, the Live deck's clip button SHALL read "Start clip buffer" and start
the buffer when clicked.

#### Scenario: Buffer off
- **WHEN** the clip buffer is off and the user clicks the deck's clip button
- **THEN** the clip buffer starts and the button changes to Clip that

### Requirement: Top bar without duplicates
The top bar SHALL NOT repeat sections the sidebar has (Clips, Automation, Settings) and SHALL NOT
hold the theme toggle. Those actions SHALL stay in the sidebar, Settings and the command palette,
with their shortcuts.

#### Scenario: Opening Settings
- **WHEN** the user wants Settings while the top bar has no gear
- **THEN** the sidebar's Settings, Ctrl+, and the palette each open it

### Requirement: Status bar priorities
The status bar SHALL show fps, health and stream status ahead of troubleshooting details. Render
time and the GPU name SHALL be in the fps tooltip and Stats, and the AI assistant notice SHALL use
faint text.

#### Scenario: Hovering fps
- **WHEN** the user hovers the fps readout
- **THEN** a tooltip shows the render time and the GPU

### Requirement: Keyboard focus on every control
Buttons, icon buttons, switches and segmented controls SHALL take focus with Tab in reading order,
show a visible focus ring while focused from the keyboard, and act on Enter or Space.

#### Scenario: Keyboard only
- **WHEN** the user presses Tab until Record is focused and presses Enter
- **THEN** a focus ring marks Record and recording starts

#### Scenario: Pointer click
- **WHEN** the user clicks a button with the mouse
- **THEN** no focus ring is drawn

### Requirement: Status marks beyond the deck
The destinations panel, the status bar and mixer rows SHALL mark states with the same shapes as
the Live deck, at least 10 px, not colour alone.

#### Scenario: Destinations panel
- **WHEN** a destination is reconnecting
- **THEN** its row in the destinations panel shows the reconnecting mark, not only an amber dot

### Requirement: Unavailable sources on the preview
When a visible item in the program scene has an unavailable source, the stage SHALL show a notice
over the preview naming the source and giving its reason. With several such items it SHALL name
the first and say how many more there are. The notice SHALL go away when the sources are back or
hidden, and it SHALL NOT take clicks meant for the preview.

#### Scenario: Waiting for a game
- **WHEN** the Gameplay scene's Game capture is visible and no game is running
- **THEN** the stage shows "Game: Waiting for a game. Start one, or switch it to fullscreen or
  borderless"

#### Scenario: Several unavailable sources
- **WHEN** three visible items in the program scene have unavailable sources
- **THEN** the notice names the first and adds "and 2 more"

#### Scenario: Source comes back
- **WHEN** the game starts and the Game capture becomes active
- **THEN** the notice goes away

#### Scenario: Hidden item
- **WHEN** only a hidden item's source is unavailable
- **THEN** no notice is shown

### Requirement: Clipping on sound knobs
A sound knob SHALL show a red mark when its source has peaked at 0 dB since the mark was last
cleared, the same state as the mixer's CLIP marker. Its hint SHALL say the sound is too loud and
how to fix it. Clicking the mark SHALL clear it in both places.

#### Scenario: Loud microphone
- **WHEN** the microphone peaks at 0 dB
- **THEN** its knob shows the red mark, and hovering says "Too loud: viewers hear distortion.
  Drag it down, or add a Limiter."

#### Scenario: Clearing the mark
- **WHEN** the user clicks the red mark on a knob
- **THEN** the mark goes away on the knob and in the mixer

### Requirement: Plain hints for technical settings
Technical stream and recording settings SHALL carry a hint that says in plain words what the
setting does and when to change it: the server, encoder, bitrate and audio track of a stream;
the rate control, keyframe interval and quality of a recording; and YouTube's latency,
auto-start, auto-stop and made-for-kids options. Icon-only top-bar buttons SHALL have tooltips
that say what they do, not only their name.

#### Scenario: Bitrate
- **WHEN** the user looks at a destination's Bitrate
- **THEN** the hint explains that higher looks sharper but needs a faster upload, and points to
  Optimize for this PC to pick one

#### Scenario: Replay buffer button
- **WHEN** the user hovers the replay buffer button
- **THEN** the tooltip says it keeps the last moments so they can be saved as a clip
