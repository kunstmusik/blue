## ADDED Requirements

### Requirement: Scheduled Track playback recipes

Blue SHALL prepare bounded, independently keyed Score Track events and reuse qualified constant-tempo stretch recipes through the existing portable model.

#### Scenario: Concurrent sources

- **WHEN** eligible excerpts overlap
- **THEN** each reader has independent timing and a stable media assignment

#### Scenario: Timing limits

- **WHEN** stretching would cross an unsupported change of tempo
- **THEN** preparation declines without approximating the tempo

#### Scenario: Original timing

- **WHEN** a variable clock can render through ordinary CSD
- **THEN** the scheduled limitation cannot disable supported ordinary playback
