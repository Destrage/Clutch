## ADDED Requirements

### Requirement: Chat Overlay Test Lines
The Chat overlay settings SHALL have a Test button that adds a few sample lines (from more than
one platform, with an emote and a long name) to that overlay, so its style can be checked while
not live. Test lines SHALL fade like real ones and SHALL NOT reach other overlays or macros.

#### Scenario: Styling off air
- **WHEN** the user clicks Test on a Chat overlay while not streaming
- **THEN** sample lines appear on that overlay and fade after its fade time
