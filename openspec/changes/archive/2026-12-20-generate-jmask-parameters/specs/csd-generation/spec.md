## ADDED Requirements

### Requirement: JMask generation pipeline

Blue SHALL sample each generator in Electron field order and apply enabled mask, quantizer and accumulator in sequence.

#### Scenario: Repeatability

- **WHEN** a seeded mask is compiled twice
- **THEN** both runs begin with independent state and produce the same score

#### Scenario: Invalid step

- **WHEN** a modifier would prevent the clock from advancing
- **THEN** fail generation without hanging

#### Scenario: Independent shuffle draws

- **WHEN** a heap permutation precedes a seeded random field
- **THEN** the permutation does not consume a draw from that field's stream
