## ADDED Requirements

### Requirement: Consistent live mixer projection

The portable model SHALL validate gate, route and rack projections before updating retained playback state. Unavailable shared state MUST yield a distinguishable failure without guessing a control value.

#### Scenario: Rejected projection

- **WHEN** a late validation fails after computing gates
- **THEN** the next projection retains the previous valid mute and Send decisions, including on a removed strip.

#### Scenario: Failed routing memory

- **WHEN** a gate, shape, rack or routing owner cannot be trusted
- **THEN** no candidate built from that state is published. A newly compiled plan can start independently.
