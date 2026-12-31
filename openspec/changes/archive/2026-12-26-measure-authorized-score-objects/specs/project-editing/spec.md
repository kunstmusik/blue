## ADDED Requirements

### Requirement: Host-backed objective measurement of selected PolyObjects

Blue SHALL allow a native caller to prepare one reversible duration edit on an exact committed snapshot using a caller-authorized compile host. Ordinary selection patches SHALL remain host-free and accept only authored targets for this command.

#### Scenario: Measure selected placements together

- **WHEN** a mixed selection includes a PolyObject with an authorized script, muted and non-solo rows, a nonzero start and enclosing transformations
- **THEN** the model measures local note ends relative to that PolyObject, including tied duration and unmuted non-solo rows, preserves authored units, validates all destinations and swaps the values once

#### Scenario: Fail or cancel a measurement

- **WHEN** a member returns no notes, invalid bounds, a denied dependency or cancellation
- **THEN** publish no command, keep the previous history and redo branch, and never invoke an External command

#### Scenario: Submit and replay

- **WHEN** an authorized result is submitted, undone and redone
- **THEN** exact coordinates and stable placement keys follow one history entry without calling the host again, and an unchanged result produces no edit

#### Scenario: Reject another snapshot

- **WHEN** document, revision or history identity differs from the measured snapshot, including a divergent clone at the same revision
- **THEN** reject the entire operation before applying any value
