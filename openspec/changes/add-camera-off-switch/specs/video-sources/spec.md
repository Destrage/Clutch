## ADDED Requirements

### Requirement: Turning a Camera Off
A camera source SHALL have a switch that turns its camera off and on. Off SHALL close the device so that
other apps can use it, and SHALL keep the source, its place in scenes and its other settings. The switch
SHALL apply to every source in the setup that uses the same camera, as one undoable step. The choice SHALL
be saved with the setup, and nothing in Clutch SHALL open a camera in the open setup that is off.

#### Scenario: Turning it off
- **WHEN** the user turns off a camera that is used in three scenes
- **THEN** Clutch closes the device, another app can open it, and the source is still in all three scenes

#### Scenario: Two sources, one camera
- **WHEN** two sources use the same camera and the user turns it off from one of them
- **THEN** both are off and the device is closed, and one undo brings both back

#### Scenario: Restart
- **WHEN** Clutch starts with a setup whose camera is off
- **THEN** the camera isn't opened, also not when the user looks at the source's settings

#### Scenario: Adding the same camera again
- **WHEN** the user adds another source for a camera that is off
- **THEN** the new source is off too and the camera stays closed

#### Scenario: Turning it on
- **WHEN** the user turns the camera on again
- **THEN** the picture comes back with the same format, avatar and filters as before

### Requirement: A Camera That Is Off Shows Nothing
While a camera is off, its sources SHALL be transparent, with no earlier picture and no avatar. This SHALL
hold for the preview, streams, recordings, clips and the virtual camera.

#### Scenario: Turned off while live
- **WHEN** the user turns the camera off while streaming
- **THEN** the camera picture leaves the canvas and what is behind it shows

#### Scenario: Turned off while recorded
- **WHEN** a camera that is being recorded in its own file is turned off
- **THEN** the file goes on without a picture and still lines up with the other files

### Requirement: Closing a Camera Doesn't Disturb the Output
Turning a camera off or on, or deleting its source, SHALL NOT hold up rendering, also when the camera has
stopped responding. Clutch SHALL log when a camera has started and when it has been closed.

#### Scenario: Stalled camera
- **WHEN** the user turns off a camera that has stopped sending pictures while a recording runs
- **THEN** the canvas keeps its frame rate

#### Scenario: Off and on quickly
- **WHEN** the user turns a camera off and on again right away
- **THEN** the picture comes back without a message that the camera is in use

#### Scenario: Looking in the log
- **WHEN** a camera source is turned off or deleted
- **THEN** the log says that the camera stopped once the device is closed
