## ADDED Requirements

### Requirement: BlueSynthBuilder instrument drafts

A builder instrument SHALL accept reversible edits to its code, always-on text, globals and comments without replacing controls or UDO definitions.

#### Scenario: Edit a builder

- **WHEN** an instrument draft is applied and saved
- **THEN** undo and redo preserve the assignment, interface and unrelated project data and reload retains the applied code
