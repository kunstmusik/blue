## ADDED Requirements

### Requirement: Edit project opcode text independently of overloads

The document SHALL expose project UDOs in authored order with distinct runtime identities and let native Rust and WASM callers replace code, comments or both on one identified definition through a single reversible operation.

#### Scenario: Edit the second overload

- **WHEN** a caller edits the second of two same-name definitions with a current document, revision and key
- **THEN** only the supplied fields of that definition change and the original signatures, order, first definition and embedded resources survive save and reload
- **AND** undo and redo restore exact text and identities, and generation uses the committed definition on explicit replay

#### Scenario: Protect a pending branch

- **WHEN** a request is stale, foreign, empty, malformed, contains invalid XML text or names a missing key
- **THEN** the caller receives a diagnostic without changing the document, revision, history or playback
- **AND** an identical valid replacement reports no change and preserves redo
