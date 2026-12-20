## ADDED Requirements

### Requirement: Shared project SoundObject operations

The project SHALL distinguish linked Instances and independent SoundObjects, preserve identity across history, and reject unsafe deletion of referenced definitions.

#### Scenario: Insert from a definition

- **WHEN** the composer requests a linked placement or separate copy
- **THEN** the resulting placement has the requested link semantics across undo, redo and reload

#### Scenario: Protect references

- **WHEN** the composer edits or removes a shared definition
- **THEN** all linked placements follow a valid edit and removing a referenced definition is rejected atomically
