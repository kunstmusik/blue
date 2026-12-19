## ADDED Requirements

### Requirement: Reversible arrangement editing

Native and WASM callers SHALL be able to create GenericInstruments, edit names, IDs, enabled state, body, comments and global text, remove assignments and copy and paste independent GenericInstruments. The document MUST validate the originating document, revision, stable target, clipboard and affected references before publication. Only an opaque history record may restore a detached runtime key.

#### Scenario: Change identifiers and restore membership

- **WHEN** an assignment is renumbered, removed and restored through history
- **THEN** its stable identity follows the assignment, its order and supported routing are recovered and a newly created assignment has a distinct identity

#### Scenario: Invalid or unsafe assignment edit

- **WHEN** an edit has a stale target, invalid ID, ambiguous dependency, malformed paste or invalid text
- **THEN** the document, history state and generation remain unchanged and the caller receives a diagnostic

#### Scenario: Authored fields and independent copies

- **WHEN** a GenericInstrument is edited with other pending text, copied and pasted, then saved and reopened
- **THEN** the original and copy retain independent authored fields and embedded opcodes and supported generated projects match the live TypeScript reference
