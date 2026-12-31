## ADDED Requirements

### Requirement: Project UDO definitions and order

The portable document SHALL support adding, editing, duplicating, reordering and removing project UDOs by stable identity on native and WASM.

#### Scenario: Copy and replay

- **WHEN** the second of two overloads is duplicated and moved then removed and restored
- **THEN** the copy has an independent key, replay restores that key and the original order and authored text survive reload

#### Scenario: Reject unsafe definition changes

- **WHEN** an edit is stale, malformed or would break known references
- **THEN** the project, history, revision and redo authority remain unchanged
