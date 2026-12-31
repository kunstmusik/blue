## ADDED Requirements

### Requirement: Detached BlueSynthBuilder opcode body preparation

The portable resource editor SHALL prepare changes to the bodies and comments of existing private opcodes together with supported root fields of one detached BlueSynthBuilder instrument as one validated replacement.

#### Scenario: Select one occurrence

- **WHEN** the second of two same-name definitions is edited alongside the instrument comment
- **THEN** canonical reload shows only the requested changes with original declaration order, signatures, styles, other comments, widget and parameter identities, bindings, automation and presets intact
- **AND** the original resource remains unchanged

#### Scenario: Reject an invalid combination

- **WHEN** a private edit is stale, repeated, unavailable for the owner, malformed or combined with an invalid root edit
- **THEN** preparation rejects the whole batch without exposing a partial replacement or mutating the original
