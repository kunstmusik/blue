## ADDED Requirements

### Requirement: Project a removal that supersedes a pending Mixer move

The portable model SHALL isolate a removal of the first waiting processor from the subsequent pending move and locally unavailable insertion.

#### Scenario: Cut or remove the first mover

- **WHEN** two distinct enabled processors move from Pre in sequence immediately before one locally unavailable effect pasted at the end of a nonempty Post chain on the same strip and the first mover is removed
- **THEN** the isolated view omits the removed processor and the unavailable insertion and keeps the second processor at its original position without mutating the project

#### Scenario: Resolve the unavailable append

- **WHEN** the composer removes the original unavailable processor or explicitly corrects its definition code in a single edit on the same branch
- **THEN** removal needs only the final image while correction places the corrected processor before applying the remaining move
- **AND** no intermediate image reinstates the removed processor

#### Scenario: The sequence is interrupted

- **WHEN** a different target, revision gap or replay interrupts the placement sequence
- **THEN** the unconfirmed sequence cannot authorize further dependent changes
