## ADDED Requirements

### Requirement: Portable UDO exchange

The document SHALL import validated definitions atomically with distinct keys, export standalone Blue XML and Csound declarations, and preserve overloads and replay authority.

#### Scenario: Partial input

- **WHEN** a malformed or stale batch follows a valid definition
- **THEN** the destination and history remain unchanged

#### Scenario: Import overloads

- **WHEN** two supported declarations of one name have different inputs
- **THEN** insertion preserves order and both signatures through undo, redo and reload
