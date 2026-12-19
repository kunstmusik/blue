## ADDED Requirements

### Requirement: Arrangement authoring controls

The desktop SHALL offer creation, enabled state, name and ID editing, copy, paste and removal from Orchestra. It MUST preserve assignment identity across sorting, settle pending edits, protect unsupported dependencies and route changes through project history. The clipboard MUST retain a detached instrument copy independently of its source.

#### Scenario: Create and generate

- **WHEN** a GenericInstrument is created, named, assigned an ID and edited, saved and reopened
- **THEN** the assignment and code remain editable and the generated instrument is usable for project playback

#### Scenario: Copy, paste and remove

- **WHEN** the user copies an instrument, changes its source, pastes it into an available slot and removes the pasted assignment
- **THEN** the pasted data is independent and undo and redo restore the intended member, order, selection validity and dirty state

#### Scenario: Conflicting operation

- **WHEN** an ID is invalid or occupied, a target is stale, a draft conflicts or a dependency makes removal unsafe
- **THEN** the table retains the accepted state and the project remains recoverable without a partial edit
