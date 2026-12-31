## ADDED Requirements

### Requirement: Looping linked Track audio

Generation SHALL support authorized simple linked Track loops over the original source and preserve mixer routing and non-looping behavior.

#### Scenario: Seek into a loop

- **WHEN** playback starts after a source wrap
- **THEN** the note starts at the corresponding source phase and stops at the earlier of its authored end and the requested render boundary

#### Scenario: Keep distinct routing

- **WHEN** two placements share a source with different looping behavior
- **THEN** each retains its own playback mode and assigned signal path

#### Scenario: Reject missing media

- **WHEN** a looping file is unavailable or outside the grant
- **THEN** the host reports the failure without silently substituting audio
