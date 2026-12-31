## ADDED Requirements

### Requirement: Instrument preset manager

The interface SHALL expose the preset tree and authoring actions on the current BlueSynthBuilder instrument.

#### Scenario: Manage the selected preset

- **WHEN** the user opens the preset manager and selects a nested entry
- **THEN** commands target the selected item in the originating assignment and the tree reflects accepted history edits

#### Scenario: Avoid stale dialog commands

- **WHEN** a prompt is cancelled or loses its document or frame
- **THEN** no stale command is published
