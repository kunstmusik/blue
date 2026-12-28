## ADDED Requirements

### Requirement: Qualify paired gain control mode publication

Before enabling live manual release through paired gain and mode definitions, the implementation SHALL demonstrate atomic publication on a held ordinary Score processor with measured stereo output. It SHALL preserve the existing automation after a rejected batch.

#### Scenario: Release a running curve then restore it

- **WHEN** a qualified paired publication switches an installed automated gain to a fixed amount and then back
- **THEN** both channels enter the same ten-millisecond transition from the preceding sounding value
- **AND** automation resumes on one common block at elapsed Score time without restarting the voice

#### Scenario: A bad control pair is rejected

- **WHEN** a batch targets one valid definition and one missing definition
- **THEN** the prior sounding processor and both current controls remain intact
