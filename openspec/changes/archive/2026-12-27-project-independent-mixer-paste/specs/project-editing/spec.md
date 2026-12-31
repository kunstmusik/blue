## ADDED Requirements

### Requirement: Independent Mixer paste projections

The portable model SHALL distinguish one disjoint single effect paste after the waiting group from a dependent or ambiguous edit, retaining the new runtime key in each projection without modifying authored state.

#### Scenario: Independent paste after a blocked group

- **WHEN** an observed middle effect paste, cross-strip move before it and grouped effect paste before the mover are immediately followed by a single effect paste on another chain distinct from both the source and destination
- **THEN** the detached first view contains only the independent change relative to the base, with its exact inserted key and both original chains restored
- **AND** removal of the middle effect yields the move before the full document, while an explicit code correction yields the corrected paste then the move before the full document
- **AND** these views use only observed earlier delivery slots in order and preserve the independent effect, authored identities, history and actual revision

#### Scenario: Reject ambiguous independent observations

- **WHEN** the new entry overlaps either chain, repeats the independent paste, crosses a branch or revision gap, or comes from replay
- **THEN** the proof cannot authorize the independent view or release its continuation
