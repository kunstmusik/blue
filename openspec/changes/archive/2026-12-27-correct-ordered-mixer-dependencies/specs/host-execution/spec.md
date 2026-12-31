## ADDED Requirements

### Requirement: Resolve an excluded Mixer processor by correcting its definition

Ordinary managed Score playback SHALL admit a proven correction of a locally excluded processor before releasing the waiting cross-strip move and the dependent group. The prior exclusion alone SHALL NOT grant a retry of a native preparation or publication.

#### Scenario: Correct the unavailable insertion anchor

- **WHEN** a locally excluded insert, a move before that insert and a group immediately before the mover are followed by an explicit compatible definition correction of the same insert on the same branch
- **THEN** the corrected insert is acknowledged at its original site before the move and the move is acknowledged before the whole group
- **AND** the Send retains its owner, the Master delay continues last and the running Score keeps its transport
- **AND** the correction is one project action and its intermediate audio projections are absent from project history

#### Scenario: Lose authority during correction

- **WHEN** ownership changes, the pass ends, a stage is refused or superseded, or a required acknowledgement is absent or inconsistent
- **THEN** the waiting stages cannot use that attempt to publish further work
- **AND** a known refusal retains the last confirmed sound and an uncertain adoption retires the affected pass without retry

#### Scenario: Revisit an excluded definition

- **WHEN** settled Undo and Redo revisit the original unsupported and corrected definitions
- **THEN** project history restores the authored states without installing another copy or retrying a declined write
