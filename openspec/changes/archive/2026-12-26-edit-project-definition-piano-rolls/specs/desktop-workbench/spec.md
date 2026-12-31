## ADDED Requirements

### Requirement: Use the shared editor for a Project SoundObject PianoRoll

The desktop SHALL bind the existing Piano Roll controls to the selected Project SoundObject PianoRoll and keep editing, validation and undo with its owner. Merely opening the editor SHALL have no playback or script side effects.

#### Scenario: Route focus and changes

- **WHEN** composers edit notes in a project definition and park it alongside a dirty user item
- **THEN** returning restores only the project draft, local undo operates there and definition Save creates one project action without writing the user library

#### Scenario: Guard local input and delayed work

- **WHEN** an invalid field or composition blocks navigation
- **THEN** the original editor retains its draft and focus
- **AND** after a successful switch or remount a delayed paste, blur or pointer release from the previous frame cannot mutate either owner

#### Scenario: Commit once and recover

- **WHEN** a composer completes a note drag and cancels a second one
- **THEN** one undoable change remains in the local item draft, with no durable publication until Save
- **AND** Escape restores the committed geometry and consumes the event before transport handling

#### Scenario: Resolve an interrupted publication

- **WHEN** a pending shared definition save is blocked or fails during close
- **THEN** the transition stops with the unresolved draft recoverable
- **AND** only an accepted replacement advances project history and the project file requires its own successful save
