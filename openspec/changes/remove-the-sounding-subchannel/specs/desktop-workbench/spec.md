## ADDED Requirements

### Requirement: Remove and restore a sounding Subchannel

The shared Mixer SHALL atomically remove an eligible saved Subchannel, its processor and outgoing path while retaining its incoming Send and changing that Send’s destination to Master.

#### Scenario: Delete and restore

- **WHEN** the user removes the single eligible Subchannel during a held Clip and undoes the edit
- **THEN** the incoming Send stays at its tap and amount, Master remains last, and Undo restores the exact authored keys, order and routes with fresh runtime owners

#### Scenario: Unsafe removal

- **WHEN** the graph has a protected writer or a retired control targets the restored channel
- **THEN** no such operation may partially modify the active routing or target a new owner
