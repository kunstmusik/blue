## ADDED Requirements

### Requirement: Use the shared editor for a user library PianoRoll

The desktop SHALL bind the existing Piano Roll controls to the selected user library PianoRoll and keep editing, validation and undo with its owner. Merely opening the editor SHALL have no playback or script side effects.

#### Scenario: Route focus and changes

- **WHEN** composers park a dirty user roll beside a dirty shared definition then return to it and undo a note
- **THEN** the user item's own history changes, the definition's draft survives and project dirty state and undo availability stay exactly as before

#### Scenario: Guard local input and delayed work

- **WHEN** an invalid field or composition blocks navigation
- **THEN** the original editor retains its draft and focus
- **AND** after a successful switch or remount a delayed paste, blur or pointer release from the previous frame cannot mutate either owner

#### Scenario: Commit once and recover

- **WHEN** a composer completes a note drag and cancels a second one
- **THEN** one undoable change remains in the local item draft, with no durable publication until Save
- **AND** Escape restores the committed geometry and consumes the event before transport handling

#### Scenario: Resolve an interrupted publication

- **WHEN** a pending user item save is blocked or fails during close
- **THEN** the transition stops with the unresolved draft recoverable
- **AND** an uncertain result requires reconciliation before another write
