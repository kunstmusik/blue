## ADDED Requirements

### Requirement: Resolve a stock constant for one live Master insert

An ordinary ordered stereo Score pass with an empty startup rack and independent sources SHALL support a single unbound Master Pre effect multiplying the left lane by Csound's stock M_PI token and passing the right lane unchanged. Preparation SHALL resolve the generated token through the running engine.

#### Scenario: Insert and restore the constant gain

- **WHEN** the qualified gain is inserted, removed and restored
- **THEN** the acknowledged changes follow the existing processor envelopes and leave the right lane dry

#### Scenario: Refuse an unverified dependency

- **WHEN** a different macro, compound expression or unverified definition is submitted
- **THEN** the previous mix continues without a new program from the unverified source
