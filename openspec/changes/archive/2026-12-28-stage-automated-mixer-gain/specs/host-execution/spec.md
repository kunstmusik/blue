## ADDED Requirements

### Requirement: Couple staged Score automation to the inserted Mixer owner

The ordinary Score host SHALL allow an explicitly qualified automated gain insertion only with a fresh private channel, matching staged curve and confirmed processor placement. It SHALL keep the new automated owner separate from manual preview authority.

#### Scenario: Insert a gain into a qualified running Score

- **WHEN** the host accepts an eligible new automated gain on an otherwise unchanged empty-start processor graph
- **THEN** it reserves the logical channel and installs the curve before publishing that gain
- **AND** only a confirmed adoption establishes the new sounding owner

#### Scenario: Preparation cannot complete

- **WHEN** the staged insertion is definitively cancelled or refused before adoption
- **THEN** the host withdraws the staged definition and retains the previous sounding graph without recycling the logical alias
- **AND** if delivery or withdrawal is uncertain the host retires the session without blindly retrying a mutation

#### Scenario: Recover an unknown outcome from a graph snapshot

- **WHEN** the host attempts to establish adoption from a matching snapshot
- **THEN** the adoption must follow the last observed completed block, including startup
- **AND** reservations cannot substitute for installed owners, and only draining processors may account for excess cold ownership
