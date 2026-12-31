## ADDED Requirements

### Requirement: Reversible pattern row text

The document SHALL edit one name or one score in a directly placed pattern through a typed, revision-bound operation and preserve all other row and placement data on native and WASM.

#### Scenario: Rename and rescore

- **WHEN** a pattern row is renamed and then given multiline Csound text
- **THEN** the new name and exact text survive XML reload, only the score changes generated events, and undo and redo restore the prior and new states

#### Scenario: Rejection and no change

- **WHEN** an edit is unchanged, malformed, stale, contains invalid XML text or points at an absent row
- **THEN** the document revision and history remain intact
