## ADDED Requirements

### Requirement: Keep shared panning through routing changes

Qualified shared panning SHALL apply to the correct signal in processing order without changing an unrelated path.

#### Scenario: Two taps

- **WHEN** a held voice is routed through a supported panner
- **THEN** Pre and Post signal levels follow the configured mode and tap order

#### Scenario: Reversal

- **WHEN** a supported Balance change is cancelled or undone
- **THEN** playback retains its owner and returns to the confirmed stereo mix
