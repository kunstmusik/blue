## ADDED Requirements

### Requirement: Atomic changes to a group of piano notes

The document SHALL accept typed moves, resizes and removals of multiple distinct existing notes on a directly placed roll. A changed batch SHALL advance one revision, produce one native inverse and retain unrelated data, note keys and authored order.

#### Scenario: Edit a chord and undo

- **WHEN** notes 0 and 2 of the first placement in pianoRoll.blue move one beat and one scale degree, then lose one beat from the left, then are removed
- **THEN** each command produces the same XML, ordered notes and realtime and disk CSD as live TypeScript, including after reload
- **AND** undo and redo restore each exact state including fields, templates and stable identities independently of engine availability

#### Scenario: Reject an invalid set before editing

- **WHEN** a group is empty, repeats an index, includes a missing note, contains an invalid late value, uses stale targets or mixes payload shapes
- **THEN** the request fails without changing any note, revision, history or pending compilation
- **AND** a fully unchanged valid move or resize reports no change and retains redo
