## ADDED Requirements

### Requirement: Project effect editing

The document SHALL apply an edit to one identified project effect as one reversible change, protecting sibling effects, bindings and previously authored opcode content.

#### Scenario: Change a project effect

- **WHEN** a knob value or a complete validated definition is submitted at the current revision
- **THEN** only that effect changes, generated CSD uses the new values and undo and redo restore the exact previous and next states

#### Scenario: Reject invalid or stale effect changes

- **WHEN** a send, deleted entry, stale revision, invalid field or unsafe widget operation is submitted
- **THEN** the document and history remain unchanged
