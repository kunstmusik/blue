## ADDED Requirements

### Requirement: Private opcode drafts for user library effects

The Library Item Editor SHALL let composers open a saved user effect through Libraries, inspect its existing private UDO declarations and edit their bodies and comments independently of parent fields, project definitions and other library items.

#### Scenario: Edit one private definition

- **WHEN** a composer activates an effect from Libraries, selects the second of two identical declarations and changes its code
- **THEN** local undo and redo affect that body alone and the visible effect code editors offer effect-private completion without borrowing project UDOs
- **AND** selecting a same-name item and returning restores the pending text and selection without changing the project, playback or stored effect

#### Scenario: Save and reopen

- **WHEN** the composer saves a changed private body and comments with pending parent code and comments
- **THEN** the selected item advances one revision and reopening shows each change in its own field
- **AND** the other same-name effect and prior Mixer copies remain unchanged

#### Scenario: Protect private-only edits

- **WHEN** a competing revision blocks a private-only save and the composer cancels conflict resolution or close
- **THEN** the pending edit remains recoverable and the peer's stored effect remains intact
- **AND** explicit discard leaves the peer revision unchanged

#### Scenario: Retire obsolete editors

- **WHEN** the editor switches to an effect with no private definitions
- **THEN** the UDO view identifies the empty effect list and exposes no editable private field
- **AND** stale input and completion callbacks from the former item cannot affect the current draft
