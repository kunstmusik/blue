## ADDED Requirements

### Requirement: Project an inserted gain on the original Score clock

The portable model SHALL distinguish the curve of an eligible newly pasted automated gain from manual control and compiled startup writers. It SHALL project that curve on the original ordinary Score pass clock.

#### Scenario: Insert an automated copy after Play

- **WHEN** the destination receives a qualified single-knob gain with an enabled continuous multipoint curve
- **THEN** the proposal identifies the new owner, binding and placement and uses seconds relative to the original render start
- **AND** the curve is independent of the instant of Paste

#### Scenario: Avoid granting unconfirmed control

- **WHEN** the proposed gain has an ambiguous, stale or incompatible binding or the running profile is unsupported
- **THEN** projection fails without changing the confirmed sound
- **AND** neither the projection nor the manual path grants permission to publish a gain without its curve
