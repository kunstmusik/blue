## ADDED Requirements

### Requirement: AudioClip source boundaries and waveform inspection

Blue SHALL expose reversible source-range changes for Score Track clips and local waveform magnification.

#### Scenario: Bounded recording

- **WHEN** an author selects a valid interval
- **THEN** the source bounds and displayed timing match the selected excerpt after reload

#### Scenario: Local zoom

- **WHEN** a user changes waveform magnification
- **THEN** other timelines and project history are unaffected

#### Scenario: Rejected input

- **WHEN** a new bound is invalid
- **THEN** the existing excerpt survives unchanged
