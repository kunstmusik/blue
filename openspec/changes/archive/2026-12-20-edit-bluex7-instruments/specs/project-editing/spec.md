## ADDED Requirements

### Requirement: BlueX7 voice authoring

Native Rust and WASM SHALL allow assignment-scoped BlueX7 creation, editing and SysEx import through reversible operations.

#### Scenario: Edit and replay

- **WHEN** a voice changes and the edit is undone and redone
- **THEN** the same assignment retains its parameter bindings and the committed voice survives canonical reload

#### Scenario: Reject an invalid edit

- **WHEN** a voice request targets stale or invalid data
- **THEN** no part of the edit is published and history is preserved
