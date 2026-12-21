## ADDED Requirements

### Requirement: AudioClip calibration and duration entry

Blue SHALL allow direct BPM, beats and Original seconds entry on eligible Score Track recordings through typed document operations.

#### Scenario: Calibration

- **WHEN** a user supplies a positive source tempo
- **THEN** the current excerpt supplies the duration for beat calibration

#### Scenario: Reverse duration

- **WHEN** a reverse Original excerpt receives a shorter duration
- **THEN** the audible starting edge stays anchored

#### Scenario: Unavailable source

- **WHEN** a requested conversion needs missing recording metadata
- **THEN** the editor reports a failure without changing the clip
