## ADDED Requirements

### Requirement: Effect instance UDO batches

The portable Mixer SHALL validate embedded UDO changes inside one reversible effect transaction without retargeting another effect or changing its bindings.

#### Scenario: Reject one step

- **WHEN** a later edit is invalid or refers to another instance
- **THEN** the whole batch fails without changing the document or replay authority

#### Scenario: Replay after a move

- **WHEN** a changed effect is reordered and the edits are undone and redone
- **THEN** the same instance and its authored definitions are restored
