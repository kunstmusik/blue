## ADDED Requirements

### Requirement: Shared stock Score playback

The Rust playback path SHALL implement shared stock score playback within the negotiated shared engine contract.

#### Scenario: Eligible project

- **WHEN** the shared stock feature is available for a track-free project
- **THEN** an empty event pass owns the transport while the embedded score supplies the music

#### Scenario: Reject unsupported publication

- **WHEN** readiness is absent or a stale response arrives
- **THEN** no second writer starts and no unconfirmed control is treated as applied
