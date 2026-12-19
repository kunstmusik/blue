## ADDED Requirements

### Requirement: Reversible piano roll note creation and removal

The document SHALL append one validated note or remove one revision-bound note in a directly placed roll on native and WASM hosts. Runtime note identities SHALL be unique within a document, survive sibling edits and replay, and stay outside authored XML.

#### Scenario: Append with inherited settings

- **WHEN** a current edit adds a note at a nonnegative local time with valid pitch and finite positive duration that advances the end
- **THEN** the note follows all existing notes, uses the roll's field defaults and inherits the template
- **AND** the revision advances once and canonical XML and both CSD profiles agree with live TypeScript, including on reload without an engine

#### Scenario: Restore a removed note

- **WHEN** a user removes a middle or last note, saves and undoes the removal
- **THEN** its exact key, order, timing, fields and override return and surviving notes retain their keys even when two notes look identical
- **AND** redo removes the same event and a branch after undo never recycles an abandoned key

#### Scenario: Reject invalid structural edits

- **WHEN** the payload is malformed, the target is stale or incompatible, a note is missing or the new start, pitch or duration is invalid
- **THEN** the entire edit fails without affecting identity, content, revision, redo, the saved state or pending compilation
