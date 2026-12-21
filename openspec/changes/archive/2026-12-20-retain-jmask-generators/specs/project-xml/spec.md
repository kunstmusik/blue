## ADDED Requirements

### Requirement: Structured JMask parameters

Blue SHALL load and save the authored generator, mask, quantizer and accumulator settings as typed values.

#### Scenario: Configured parameter

- **WHEN** a field includes an oscillator, segment, list or probability generator
- **THEN** its valid settings including inactive controls survive canonical save and reload

#### Scenario: Bad field

- **WHEN** a nested element is malformed
- **THEN** reject atomically with a location

#### Scenario: Exact seed

- **WHEN** the seed is a signed 64-bit integer beyond the safe numeric range of a JavaScript number
- **THEN** XML and typed editing preserve its exact decimal value and reject out-of-range values
