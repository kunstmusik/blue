## ADDED Requirements

### Requirement: Evidence for overlapping Original-speed Track audio under tempo changes

Blue SHALL qualify Original-speed overlapping Track audio separately from variable-tempo prepared stretching.

#### Scenario: Ordinary overlapping media

- **WHEN** controlled Original-speed clips overlap across a small tempo step or ramp
- **THEN** the offline native Rust and live Electron TypeScript renders produce equivalent stereo PCM with each reader audible

#### Scenario: Cancel between prepared materials

- **WHEN** collection is cancelled between two reader materials
- **THEN** no partial result is published and a new preparation can collect both readers
