## ADDED Requirements

### Requirement: Desktop outcome attribution

Blue SHALL record compile, playback and offline audio evidence independently by exact original path and digest.

#### Scenario: No inherited playback

- **WHEN** two paths share bytes but only one has evidence
- **THEN** the other path has no inferred desktop outcome

#### Scenario: Missing evidence

- **WHEN** a verified result lacks an evidence reference
- **THEN** the import fails
