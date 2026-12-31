## ADDED Requirements

### Requirement: Placed sound object properties

Native and WASM documents SHALL expose revision-bound editable name, color, start, duration, time behavior and repeat point for supported placed GenericScore and PolyObject items, preserving authored time units, unrelated fields, nested references and keys.

#### Scenario: Change a group and its nested score

- **WHEN** a composer edits a group property and changes a child
- **THEN** undo and redo restore the corresponding XML, generated content and identities and saved projects reopen with their authored timing

#### Scenario: Reject a bad property

- **WHEN** an edit has an invalid coordinate, unsupported target, wrong document or stale revision
- **THEN** the document and retained history remain intact
