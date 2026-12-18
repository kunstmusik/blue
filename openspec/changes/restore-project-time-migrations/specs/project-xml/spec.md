## ADDED Requirements

### Requirement: Historical tempo placement

The reader SHALL migrate documented root and score tempo forms before deserializing the project. It MUST diagnose conflicting representations before publication and preserve effective timing across a canonical save.

#### Scenario: Older project

- **WHEN** a supported root PolyObject and tempo map precede the Score layout
- **THEN** the score owns the migrated time data and timing and CSD match the supported reference after reload

#### Scenario: Contradictory sources

- **WHEN** legacy and current tempo definitions conflict
- **THEN** the reader reports the offending original location and leaves the active project and source bytes intact

### Requirement: Historical ruler and timeline data

The timing owner MUST recognize documented inline pixelSecond values and retain a positive Java integer timeUnit as historical metadata independently of snap and application zoom. It MUST report unused ruler metadata and reject malformed values.

#### Scenario: Legacy ruler

- **WHEN** a supported time state contains a timeUnit of 5
- **THEN** a warning explains the inactive ruler field and copies and canonical saves retain 5 without altering snap

#### Scenario: Invalid integer

- **WHEN** the field is negative or outside Java integer range
- **THEN** validation fails at the owning field without publishing a partial document
