## ADDED Requirements

### Requirement: Mixer send authoring

The mixer SHALL present destination choices before insertion, display each send’s destination, and provide a destination and amount editor plus eligible per-entry commands.

#### Scenario: Choose a target

- **WHEN** the user chooses Add Send on an eligible Pre chain, then picks Bus
- **THEN** the chain gains one identifiable send to Bus. Cancelling the chooser adds nothing. Master cannot originate a send

#### Scenario: Adjust amount

- **WHEN** a send amount is dragged or adjusted with repeated keys
- **THEN** a completed gesture records one reversible edit and cancellation restores the exact starting value. Closing the editor preserves accepted edits

#### Scenario: Move a send

- **WHEN** the user invokes Move Send by menu or Alt+M
- **THEN** eligible strips and taps are offered, an accepted move selects the moved entry, and cancellation or feedback cannot detach the original

#### Scenario: Retarget or copy

- **WHEN** the user opens a send with an unresolved destination or a route that would cause feedback
- **THEN** the current value and unavailable choices are distinguishable and an eligible destination can be selected for repair. A stale editor cannot affect another entry
