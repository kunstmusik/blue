## ADDED Requirements

### Requirement: Offline reference for stretch at tempo boundaries

Blue SHALL verify ordinary Sync and Re-Pitch output against authored timing and channel pitches in both Rust and the Electron reference when a stretched pass exactly fills a constant-tempo interval of a varying project clock.

#### Scenario: A ramp or step ends at the onset

- **WHEN** the clock reaches 60 BPM at beat 2 by a linear ramp or step from 120 BPM and changes again at beat 3
- **THEN** the ordinary stereo render places a one-beat excerpt at 1.5 seconds after the ramp or 1 second after the step with one second of sound surrounded by silence
- **AND** Sync preserves both source pitches while Re-Pitch halves each pitch for a 120 BPM source
- **AND** prepared scheduling refuses the varying clock before acquiring media

#### Scenario: Moving a change inside the pass

- **WHEN** either change moves inside the pass by 0.01 beat or 1/48000 beat
- **THEN** the Rust and Electron disk compilers report unsupported stretch timing without emitting a playable disk score
