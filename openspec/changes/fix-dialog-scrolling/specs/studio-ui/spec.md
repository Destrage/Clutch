## ADDED Requirements

### Requirement: Dialog Header and Buttons Stay Visible
A dialog with action buttons SHALL keep its header and its button row on screen, and only the
part between them SHALL scroll when the content is taller than the window. The Go live window
SHALL keep its title, Details picker and canvases at the top and Ask before going live, Cancel,
Save and Go Live at the bottom, with the platform sections scrolling between them.

#### Scenario: Long Go live details
- **WHEN** Kick, Twitch and YouTube sections are taller than the window and the user scrolls to
  the YouTube description
- **THEN** the Details picker and the Go Live button are still visible

### Requirement: Scrolling Passes On at the End
When the wheel scrolls a scroll area that sits inside another and the inner area is already at
its end in that direction, the outer area SHALL scroll instead.

#### Scenario: Inner list at its end
- **WHEN** the pointer is over a list inside a scrolling dialog, the list is at its bottom, and the
  user scrolls down
- **THEN** the dialog's content scrolls down

### Requirement: One Scroll Area per Dialog
A dialog SHALL have at most one scroll area for its content, sized from the space actually left
between its header and footer, so it never scrolls inside another scroll area. Text boxes for
long text (such as shader code) SHALL let all of their text be reached.

#### Scenario: Stats on a short window
- **WHEN** the Stats window is opened on a 720 px tall window
- **THEN** only the stats list scrolls and Done stays visible

#### Scenario: Long shader code
- **WHEN** the shader code is longer than its box
- **THEN** the user can scroll to its last line
