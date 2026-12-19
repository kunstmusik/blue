## ADDED Requirements

### Requirement: BlueSynthBuilder groups and detached copies

The document SHALL apply grouping and paste operations atomically and preserve existing bindings.

#### Scenario: Move into a group

- **WHEN** related siblings are grouped or ungrouped
- **THEN** existing child identities are retained and undo restores the previous order and positions

#### Scenario: Reuse controls

- **WHEN** a detached copy of a nested control is pasted
- **THEN** the pasted tree has distinct identities and safe replacement keys and survives reopen
