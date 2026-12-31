## ADDED Requirements

### Requirement: Reviewed example edit exchange

Portable verification SHALL compare complete canonical XML and repeated realtime and disk CSD against live TypeScript for separately authored changes to reviewed examples on native Rust, Node WASM and Chromium WASM.

#### Scenario: Edited round trip

- **WHEN** TypeScript edits one Score placement in a disposable mixer.blue or blueLiveMidi.blue copy and Rust edits another
- **THEN** undo, redo and reload preserve the expected saves, both edits affect each generation profile, TypeScript reopens the returned project with matching output and reversing the two edits restores the original canonical save

#### Scenario: Example drift

- **WHEN** either reviewed source digest differs
- **THEN** the exchange stops before either example reaches reference generation, identifies the affected path and never updates the original inputs or generation manifest
