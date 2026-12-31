## ADDED Requirements

### Requirement: Consecutive Mixer placement proof

The portable model SHALL distinguish explicit dependent placement gestures from an equivalent final Mixer image using runtime entry identities, revision and history state. It SHALL expose a detached move projection only for the proven sequence.

#### Scenario: Remove the exact waiting anchor

- **WHEN** one project effect is pasted, an effect moves from another strip immediately before it, a nonempty group of effects is pasted immediately before the mover and the first effect is explicitly removed in consecutive observed edits
- **THEN** the model can provide the move at its original revision without the removed effect or the later group, retaining surviving identities, order and bindings
- **AND** the projection rejects edits and history replay, while the authored document keeps its revision, history, final group and XML unchanged

#### Scenario: Reject ambiguous placement history

- **WHEN** an observation is missing, replayed, folded with another edit, on another history branch or document, or names a different successor or removal target
- **THEN** no move projection is released and the rejected sequence cannot be resumed with a later matching snapshot
