## ADDED Requirements

### Requirement: Reconcile a supported future note edit

A future note move and its undo or redo SHALL qualify for live reconciliation only on a verified scheduled session with unchanged dependencies and a safe adoption boundary. The project MUST retain each committed change independently of the sounding revision.

#### Scenario: Edit and undo before the onset

- **WHEN** a supported note move, undo and redo are each applied before the affected onset
- **THEN** each accepted revision updates the pending attack exactly once, preserves unrelated sounding voices and follows normal history, saved state and note identity

#### Scenario: A revision cannot be applied in time

- **WHEN** preparation misses the safe window before submission or the engine definitively rejects an active candidate
- **THEN** the previous accepted performance remains identified and audible, the requested edit remains saveable, and the desktop distinguishes requested and applied versions with a recovery action
- **AND** an incompatible edit outside the live contract retains ordinary playback invalidation

#### Scenario: An onset passes in transit

- **WHEN** a revision reaches the engine but application before both old and new onsets in the same pass cannot be confirmed
- **THEN** the desktop reports a late or uncertain transition, retains the committed project and retires the run before explicit replay without claiming uninterrupted adoption
