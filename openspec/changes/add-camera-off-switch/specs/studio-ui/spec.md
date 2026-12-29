## ADDED Requirements

### Requirement: Camera Switch in the Studio
A camera source's settings and its menu in the source list SHALL offer "Turn camera off", or "Turn camera on"
while it is off. The source list SHALL mark a camera that is off with text or an icon, not by color alone.
A camera that is off SHALL NOT raise a health alert or a preview notice.

#### Scenario: Off on purpose
- **WHEN** the program scene has a visible camera source whose camera is off
- **THEN** the source list says "Camera is off", and there is no alert and no notice over the preview

### Requirement: No Surprises With a Camera on Air
The check before going live SHALL list the cameras that are off in the program scene. Undo and redo SHALL ask
before they turn a camera on while streaming, recording or using the virtual camera.

#### Scenario: Forgotten switch
- **WHEN** the user presses Go Live and a visible camera in the program scene is off
- **THEN** "Go live anyway?" says that this camera is off

#### Scenario: Undo while live
- **WHEN** the user turned the camera off while streaming and then presses undo
- **THEN** the studio asks first, and the camera stays off unless the user confirms
