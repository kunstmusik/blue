## ADDED Requirements

### Requirement: Managed stereo effect revisions

Blue SHALL extend eligible live stereo effect processing while preserving dependency checks and atomic publication.

#### Scenario: Changed effect

- **WHEN** a supported effect revision is accepted
- **THEN** the intended stereo output is heard in the same run

#### Scenario: Rejected effect

- **WHEN** an unsupported processor is proposed
- **THEN** the installed chain stays authoritative and a later valid revision can succeed
