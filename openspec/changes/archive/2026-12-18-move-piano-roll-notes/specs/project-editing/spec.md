## ADDED Requirements

### Requirement: Reversible note movement in placed piano rolls

The project document SHALL expose the ordered notes and grid of a directly placed PianoRoll and accept a validated operation moving one note in local time and pitch without reordering notes or changing unrelated data.

#### Scenario: Move a note in a nonstandard tuning

- **WHEN** a current operation changes one note on a thirteen-degree scale
- **THEN** the note's start and pitch, saved XML and realtime and disk CSD agree with the TypeScript model, including after reload
- **AND** undo and redo restore the corresponding coordinates, identity and content

#### Scenario: Reject a stale or out-of-bounds note operation

- **WHEN** the request has an obsolete revision, unknown placement or note, invalid time or invalid new pitch
- **THEN** the document and history are unchanged and an available redo remains available
