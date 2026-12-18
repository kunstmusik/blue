## ADDED Requirements

### Requirement: Pattern row text fields

The desktop SHALL edit row names and multiline scores inside the docked pattern editor. It SHALL bind field drafts to the active row, preserve pending input across unrelated events and publish accepted changes through project history.

#### Scenario: Finish a field

- **WHEN** the user saves, confirms a name, changes row or leaves a valid field
- **THEN** the completed field is committed once, the view displays the resulting value and outdated playback stops

#### Scenario: Cancel text or receive a stale event

- **WHEN** the user cancels with Escape or the old field sends a delayed completion
- **THEN** no unintended edit reaches the old or new row
