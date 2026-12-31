## ADDED Requirements

### Requirement: Use the shared editor for a Clips bin PianoRoll

The desktop SHALL bind the existing Piano Roll controls to the selected Clips bin PianoRoll and keep editing, validation and undo with its owner. Merely opening the editor SHALL have no playback or script side effects.

#### Scenario: Route focus and changes

- **WHEN** composers open a roll using the Clips grid and edit the selected note
- **THEN** the editor takes keyboard focus, Delete acts on notes, Edit clip still reaches metadata and no launch is requested

#### Scenario: Guard local input and delayed work

- **WHEN** an invalid field or composition blocks navigation
- **THEN** the original editor retains its draft and focus
- **AND** after a successful switch or remount a delayed paste, blur or pointer release from the previous frame cannot mutate either owner

#### Scenario: Commit once and recover

- **WHEN** a composer completes a note drag and cancels a second one
- **THEN** one undoable change remains in the owning project, with one semantic history label and a refreshed committed projection
- **AND** Escape restores the committed geometry and consumes the event before transport handling

#### Scenario: Guard the form across project frames

- **WHEN** a Clips metadata or placement dialog holds a revision and the Piano Roll is detached
- **THEN** the form remains publishable while competing note edits, project history replay and nested ruler or scale controls are blocked
- **AND** dismissal restores the controls without erasing an existing draft or starting audio

#### Scenario: Reach a bin at maximum application zoom

- **WHEN** the wrapped Clips controls would fill the available panel height at 300%
- **THEN** both controls and bins remain scrollable and Enter on the scrolled bin reaches its own roll
