## ADDED Requirements

### Requirement: Private opcode drafts in user library BlueSynthBuilder instruments

The Library Item Editor SHALL let the composer select existing embedded UDOs by occurrence, inspect their declarations, and edit code and comments independently of project UDOs and earlier transfers.

#### Scenario: Preserve draft ownership

- **WHEN** a composer edits two definitions, switches to a same-name item and returns
- **THEN** both changes and the selected definition remain with the first draft and the other item, project history, playback and saved library are unchanged
- **AND** an empty list offers no editable definition

#### Scenario: Save and transfer

- **WHEN** the composer saves a private edit with other pending instrument fields and independently inserts the saved item into Orchestra
- **THEN** the library advances once, reopening shows both edits and the new copy generates the changed opcode while earlier copies stay unchanged
- **AND** undoing the insertion leaves the library save intact

#### Scenario: Protect unresolved text

- **WHEN** a private-only draft encounters a competing write, failed reload, ambiguous receipt, cancelled close or obsolete callback
- **THEN** the editor protects unsaved work and does not overwrite another revision, retry an uncertain write automatically or clear a newer draft

#### Scenario: Resolve a parked private edit

- **WHEN** a parked private-only edit is resolved during shutdown
- **THEN** Save All includes it, Cancel retains it and explicit Discard leaves the stored item unchanged
