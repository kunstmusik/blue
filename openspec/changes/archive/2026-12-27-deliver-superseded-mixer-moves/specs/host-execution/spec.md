## ADDED Requirements

### Requirement: Apply a superseding removal in an ordinary Score session

The ordinary managed Score session SHALL isolate a removal of the first waiting processor from the subsequent pending move and locally unavailable insertion.

#### Scenario: Cut or remove the first mover

- **WHEN** two distinct enabled processors move from Pre in sequence immediately before one locally unavailable effect pasted at the end of a nonempty Post chain on the same strip and the first mover is removed
- **THEN** only the removal can take effect and the other move remains pending until the removal is confirmed and the insertion explicitly resolved

#### Scenario: Resolve the unavailable append

- **WHEN** the composer removes the original unavailable processor or explicitly corrects its definition code in a single edit on the same branch
- **THEN** removal needs only the final image while correction places the corrected processor before applying the remaining move
- **AND** no intermediate image reinstates the removed processor

#### Scenario: The sequence is interrupted

- **WHEN** the receipt, owner, pass or topology barrier fails to confirm the removal
- **THEN** the unconfirmed sequence cannot authorize further dependent changes
