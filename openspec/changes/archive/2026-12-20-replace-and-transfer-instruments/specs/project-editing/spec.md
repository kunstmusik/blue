## ADDED Requirements

### Requirement: Reversible instrument replacement

The portable document SHALL support replacing an eligible instrument with a default GenericInstrument while preserving assignment identity and rejecting broken references.

#### Scenario: Restore previous content

- **WHEN** replacement is undone
- **THEN** the prior instrument, embedded opcode targets and assignment state return exactly

#### Scenario: Reject unsafe changes

- **WHEN** an operation would orphan a dependency
- **THEN** the project, revision and history remain unchanged

#### Scenario: Independent imported definitions

- **WHEN** an imported instrument is inserted after a stable row
- **THEN** it receives a fresh numeric ID and runtime targets and the operation refuses to retarget an existing UDO call

## MODIFIED Requirements

### Requirement: Generic instrument body editing

Native Rust and WASM MUST provide document-local arrangement targets and reversible body edits for GenericInstruments. The GPUI Orchestra tab SHALL edit the selected body with the same draft protection, history, save and playback rules as score text. Body editing MUST preserve the instrument class. Explicit replacement is limited to the classes supported by the reversible instrument replacement operation.

#### Scenario: Edit a second instrument

- **WHEN** a composer selects the second of two identically named GenericInstruments and commits its body with score edits
- **THEN** only the intended fields change, one undo restores both, redo restores both edits and the canonical save reopens with the new body

#### Scenario: Invalid combined patch

- **WHEN** a combined edit has an invalid XML character, wrong target, unsupported class, foreign document or stale revision
- **THEN** no field, history entry, revision or runtime state changes

#### Scenario: Pending instrument switch

- **WHEN** a user cancels changing assignments while an instrument edit is pending
- **THEN** the existing selection, score, instrument draft and savepoint remain intact

#### Scenario: Changed playback source

- **WHEN** the instrument body is applied during playback or generation
- **THEN** the old run is invalidated and only the committed document may supply the next CSD
