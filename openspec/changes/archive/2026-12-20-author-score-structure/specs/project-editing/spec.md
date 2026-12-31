## ADDED Requirements

### Requirement: Reversible score structure authoring

The project SHALL preserve identity, references and history when creating score objects, groups and layers or moving or removing eligible layers and groups.

#### Scenario: Create nested objects

- **WHEN** a composer adds a PianoRoll, PatternObject or PolyObject to an eligible layer
- **THEN** the new subtree has fresh keys, is editable and reopens with its authored data

#### Scenario: Replay structural history

- **WHEN** a composer changes the order of two groups, removes an eligible layer and undoes both actions
- **THEN** the original keys, order and contents return

#### Scenario: Reject stale changes

- **WHEN** a target has moved or a removal would break a protected link
- **THEN** the operation fails without changing the document or history
