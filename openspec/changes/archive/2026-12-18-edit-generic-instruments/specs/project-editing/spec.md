## ADDED Requirements

### Requirement: Generic instrument body editing

Native Rust and WASM MUST provide document-local arrangement targets and reversible body edits for GenericInstruments. The GPUI Orchestra tab SHALL edit the selected body with the same draft protection, history, save and playback rules as score text. Other instrument classes SHALL retain their data with replacement disabled.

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
