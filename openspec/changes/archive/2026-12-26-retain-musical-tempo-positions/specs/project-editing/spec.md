## ADDED Requirements

### Requirement: Retained musical tempo edits

Timing edits SHALL preserve authored musical tempo positions and validate the resulting order before publication.

#### Scenario: Change a meter and revisit it

- **WHEN** the first meter changes from 4/4 to 7/8 for a point at bar 2 beat 1
- **THEN** its resolved beat moves from 4 to 3.5, its authored position remains unchanged and undo and redo restore the corresponding timing and geometry

#### Scenario: Preserve authored coordinates in beat-only edits

- **WHEN** an existing beat-only command changes BPM or curve while keeping each musical tempo position at the same beat
- **THEN** the original units and fields survive the edit and canonical reload

#### Scenario: Reject an ambiguous or invalid edit

- **WHEN** a beat-only replacement loses a musical position or a meter edit invalidates the position or its order
- **THEN** the command fails without changing XML, revision, history or geometry
