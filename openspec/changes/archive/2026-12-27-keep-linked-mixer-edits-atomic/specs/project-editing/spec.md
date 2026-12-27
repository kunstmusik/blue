## ADDED Requirements

### Requirement: Atomic linked Mixer changes across owner edits

A linked Mixer edit and its owning Arrangement or Score mutation SHALL succeed or fail together on submit, Undo and Redo.

#### Scenario: Reject a later step

- **WHEN** a valid first channel change is followed by an invalid step on application or replay
- **THEN** the project, active keys, references, history position, revision, dirty state and selection remain unchanged and a valid pending redo can still run

#### Scenario: Restore different original names

- **WHEN** a linked channel list and Track group with distinct names are renamed together and the edit is undone
- **THEN** both original names are restored and a missing owner prevents either write
