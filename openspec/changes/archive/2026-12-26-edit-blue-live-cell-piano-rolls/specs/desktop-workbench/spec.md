## ADDED Requirements

### Requirement: Use the shared editor for a Blue Live cell PianoRoll

The desktop SHALL bind the existing Piano Roll controls to the selected Blue Live cell PianoRoll and keep editing, validation and undo with its owner. Merely opening the editor SHALL have no playback or script side effects.

#### Scenario: Route focus and changes

- **WHEN** composers choose Edit Piano Roll on a disabled cell and move a note with a trigger shortcut also assigned
- **THEN** only the note changes and the trigger selection, key bindings and enabled set stay unchanged

#### Scenario: Guard local input and delayed work

- **WHEN** an invalid field or composition blocks navigation
- **THEN** the original editor retains its draft and focus
- **AND** after a successful switch or remount a delayed paste, blur or pointer release from the previous frame cannot mutate either owner

#### Scenario: Commit once and recover

- **WHEN** a composer completes a note drag and cancels a second one
- **THEN** one undoable change remains in the owning project, with one semantic history label and a refreshed committed projection
- **AND** Escape restores the committed geometry and consumes the event before transport handling

#### Scenario: Reach the same cell after editing at high zoom

- **WHEN** Saved Sets or wrapped controls would fill a constrained pane
- **THEN** the Live grid remains reachable by scrolling and Edit Piano Roll appears beside Add SoundObject
- **AND** a context press on the already inspected cell settles a valid tuning draft before binding the menu, so a subsequent Disable remains a separate undoable action
