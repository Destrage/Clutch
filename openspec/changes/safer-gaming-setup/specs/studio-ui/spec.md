## ADDED Requirements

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
