## ADDED Requirements

### Requirement: Public edit and private history boundaries

Native document editing MUST expose distinguishable error cases for invalid input, stale targets or revisions, wrong documents and exhausted capacity. Public edits SHALL contain only authorable commands. The document MUST keep restoration payloads private and retain strict named-field validation and existing WASM diagnostic text.

#### Scenario: Invalid or stale public command

- **WHEN** a caller submits a stale command or tries to deserialize an internal restore
- **THEN** the command fails without changing history, revision or document state

#### Scenario: Undo of a destructive edit

- **WHEN** the owning linear history undoes and redoes removal
- **THEN** the restored placement has its original key and ordering, and replay through a different document or branch is rejected
