## ADDED Requirements

### Requirement: Multiple audio Tracks in Clips

Player SHALL launch eligible audio Tracks on one shared clock and allow a Track to be stopped independently.

#### Scenario: Stereo scene and replay

- **WHEN** the composer launches two looping stereo Tracks, stops one, stops all and starts a fresh authorized run
- **THEN** both excerpts start together, each repeats on its own period, the other Track continues through the first Stop, Stop All restores silence and replay uses the current recordings
