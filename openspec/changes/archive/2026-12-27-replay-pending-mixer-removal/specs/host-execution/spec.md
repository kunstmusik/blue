## ADDED Requirements

### Requirement: Replay the exact confirmed superseding Mixer removal

An ordinary managed Score session SHALL reconcile a settled superseding removal through its immediately adjacent Undo and Redo without admitting either blocked move or the unavailable Post insertion.

#### Scenario: Restore and retire the removed processor

- **WHEN** the composer undoes the settled removal and then redoes it after confirmation
- **THEN** the first processor returns to its original Pre placement on Undo and leaves on Redo
- **AND** the second remains at its original Pre position until the unavailable insertion is resolved
- **AND** after confirmed Redo a qualifying correction is heard before the remaining move

#### Scenario: Interrupt a waiting history step

- **WHEN** the expected publication, history branch, owner, session or settled delivery no longer matches
- **THEN** the project history remains usable but an unconfirmed view cannot authorize another partial audio change
