## ADDED Requirements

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
