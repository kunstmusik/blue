## ADDED Requirements

### Requirement: Edit a direct PianoRoll source in a Pattern layer

The project document SHALL expose and edit a direct PianoRoll source by the pair of owning Pattern layer and source identities on native and WASM hosts. It SHALL retain the placed-roll target restrictions and apply the same roll validation and reversible operations.

#### Scenario: Edit one repeating phrase

- **WHEN** the second of two same-name rows with active steps zero and two receives a valid note move
- **THEN** only its local note changes, the note identity survives, both triggered occurrences reflect the change and the other row, outer trigger data, step length and source timing remain intact
- **AND** undo, redo and canonical reload reproduce the corresponding authored values and generated events

#### Scenario: Reject crossed owners

- **WHEN** a caller supplies a sibling row, a descendant inside a PolyObject, a non-roll, a foreign document, a stale revision or an embedded source via the placed-only API
- **THEN** the operation fails without changing content, runtime identities, revision or history

#### Scenario: Preserve redo

- **WHEN** a source edit is undone and an invalid edit or a no-op follows
- **THEN** the undone edit remains available for redo and the savepoint remains distinguishable from the monotonically advancing revision
