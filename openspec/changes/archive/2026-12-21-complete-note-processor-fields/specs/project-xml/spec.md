## ADDED Requirements

### Requirement: Random, line and time warp processor XML

Blue SHALL load and write supported RandomAdd, RandomMultiply, LineAdd, LineMultiply and TimeWarp settings in active chains and named presets using the Electron XML contract.

#### Scenario: Seed flag off

- **WHEN** a valid random processor has a stored seed with seeding disabled
- **THEN** the saved chain retains the seed and its disabled state

#### Scenario: Line text

- **WHEN** a supported time or value line contains significant whitespace
- **THEN** loading and saving preserve the line text
