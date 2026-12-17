## ADDED Requirements

### Requirement: Variable suggestions in text
The system SHALL suggest variable names while a placeholder is typed in a text source's text: the
setup's and shared variables, countdowns, the built-in values and the Channel variables, narrowed
by what has been typed, each with its group and current value. Picking one SHALL insert the name
and its closing brace as a single undoable edit.

#### Scenario: Picking a channel variable
- **WHEN** the user types `Followers: {fol` in a text source's text and picks `followers.twitch`
- **THEN** the text reads `Followers: {followers.twitch}` with the cursor after the brace, and the
  canvas shows the follower count

#### Scenario: Current value in the list
- **WHEN** the list shows `subscribers.youtube`
- **THEN** its row shows the value text sources would show now, such as `1170`

#### Scenario: Literal brace
- **WHEN** the user types `{{`
- **THEN** no list opens

#### Scenario: One undo step
- **WHEN** the user picks a name from the list and then undoes
- **THEN** the text is back to what it was before the pick

### Requirement: Unknown placeholders
The system SHALL point out, under a text source's text field, every placeholder that matches no
variable name.

#### Scenario: Misspelled placeholder
- **WHEN** a text source's text contains `{folowers.twitch}`
- **THEN** the field says `{folowers.twitch}` is unknown

### Requirement: Readable variables in conditions
The variable picker in If conditions SHALL list the read-only Channel and built-in variables as
well as the setup's own. Pickers for steps that change a variable SHALL list only variables they
can change.

#### Scenario: Channel variable in an If condition
- **WHEN** the user opens the variable picker of an If condition
- **THEN** `followers.twitch` is listed as read-only, and Set variable's picker doesn't list it
