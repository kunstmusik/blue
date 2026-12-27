## ADDED Requirements

### Requirement: Address a PatternObject in a Blue Live cell

Native and WASM documents SHALL validate document, revision, slot, Live object ID and direct PatternObject content together before publishing reversible grid edits.

#### Scenario: Preserve cell ownership

- **WHEN** a disabled PatternObject is edited next to an identically named enabled cell and saved and reopened
- **THEN** only the selected grid changes, retaining enablement, trigger assignments and saved sets
- **AND** undo and redo restore the authored rows and steps

#### Scenario: Reject a retired gesture

- **WHEN** a row shifts or a different cell replaces the selected object
- **THEN** a previous gesture cannot change either cell
- **AND** invalid batches and unchanged values preserve revision and redo
