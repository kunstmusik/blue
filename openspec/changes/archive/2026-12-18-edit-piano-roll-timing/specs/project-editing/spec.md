## ADDED Requirements

### Requirement: Change a placed roll's snap and ruler

The document SHALL edit only the targeted roll's snap and ruler settings through validated reversible operations and expose the effective grid and display formats.

#### Scenario: Configure local timing

- **WHEN** a valid step, toggle or local display change is committed
- **THEN** only that roll changes, and its XML reload, undo and redo retain the authored settings
- **AND** global ruler inheritance leaves local settings intact

#### Scenario: Keep invalid timing out of the project

- **WHEN** the format or step is unknown, stale or unchanged
- **THEN** history, the current grid and playback are unaffected
