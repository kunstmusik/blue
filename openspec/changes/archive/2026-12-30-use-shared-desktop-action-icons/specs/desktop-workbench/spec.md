## ADDED Requirements

### Requirement: Named action icons

The desktop SHALL use consistent bundled icons for compact add, remove, move, close, menu and Clips playback actions while exposing descriptive names independently of the artwork.

#### Scenario: Operate a compact action

- **WHEN** a user discovers an icon action by pointer, keyboard or assistive technology
- **THEN** the control retains its command name, disabled and focus behavior, and previous activation semantics
- **AND** icon sizing follows application zoom independently of label text

#### Scenario: Distinguish clip actions

- **WHEN** a clip or scene changes between available, queued and playing states
- **THEN** its action indicator and accessible name identify the current action and distinguish an empty slot from a stop marker
