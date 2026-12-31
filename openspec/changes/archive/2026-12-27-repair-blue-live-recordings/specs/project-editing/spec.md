## ADDED Requirements

### Requirement: Repair media stored in Blue Live cells

The document SHALL include Blue Live in exact-path media discovery and reversible replacement. A replacement MUST preserve unrelated content and cell identity.

#### Scenario: Shared and disabled sources

- **WHEN** an authorized replacement matches a Score path and a nested Live path, with another replacement in a disabled cell
- **THEN** discovery lists each path once and a single history edit repairs every matching occurrence
- **AND** undo restores the original paths and savepoint, redo restores the replacements and reopening preserves the Live data

#### Scenario: Invalid combined repair

- **WHEN** one replacement in a Live repair batch fails validation
- **THEN** all owners, revision and redo remain unchanged
