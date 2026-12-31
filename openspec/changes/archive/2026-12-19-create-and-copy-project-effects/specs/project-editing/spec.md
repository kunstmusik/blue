## ADDED Requirements

### Requirement: Project effect creation and independent copies

New, duplicated and pasted effects SHALL be validated as complete instances in the destination chain. Each copy SHALL have independent mutable state and fresh entry, widget and parameter identities as appropriate to their scopes.

#### Scenario: Duplicate an authored effect

- **WHEN** an effect with nested controls, private opcodes, parameter data, code and comments is duplicated
- **THEN** the copy is adjacent and edits to it leave the source and previous siblings intact. Undo removes only that copy and redo restores its exact identities

#### Scenario: Retained automation and destination depth

- **WHEN** a copied effect contains enabled automation or retained points and is pasted into a deeper group
- **THEN** a valid paste remains undoable after save and redo restores the same keys and curve. If the destination would exceed the XML depth limit the paste is rejected before publication

#### Scenario: Reject unsafe transfer

- **WHEN** a payload is malformed, a destination is stale, or a cut would orphan referenced parameters
- **THEN** nothing is inserted or removed. A failed cut preserves the previous clipboard and redo branch
