# Project Editing Delta

## MODIFIED Requirements

### Requirement: Playback derives from committed state

The editing session MUST invalidate generated CSD on commit, undo or redo. It MUST stop playback except for changes admitted by a verified live reconciliation contract. Compatible bound manual values, Mixer gate vectors and automation updates qualify under their respective contracts. Failed regeneration MUST disable fresh playback until recovery.

#### Scenario: Edit produces an invalid score

- **WHEN** regeneration fails after an edit
- **THEN** the session reports the failure and cannot play the previous snapshot

#### Scenario: Commit, undo or redo a compatible live control

- **WHEN** a changed manual value or gate vector is compatible with the current performance
- **THEN** history advances as usual and the active run reconciles the new committed state. Pending startup for an obsolete revision is still cancelled

#### Scenario: Update or defer a committed automation edit

- **WHEN** an automation-only edit, undo or redo commits while a compatible compiled Score is sounding
- **THEN** an eligible definition update reconciles the current run. If live update is unsafe and the retained run remains valid, it keeps its established authority with a replay-required diagnostic. The committed edit and its exact inverse remain independently saveable
