## ADDED Requirements

### Requirement: Reviewed example exchange offline audio

The opt-in comparison SHALL check both authored handoffs for mixer.blue and blueLiveMidi.blue against live TypeScript using native Rust and Node WASM disk CSD, separately from application playback.

#### Scenario: Two successive edits

- **WHEN** the verified level edit and returned timing edit are rendered offline
- **THEN** each handoff matches the complete TypeScript stereo PCM at the expected rate and duration, both channels are active, and each edit changes the expected audio relative to its predecessor

#### Scenario: Unexpected execution input

- **WHEN** a reviewed source digest, canonical exchange, generated profile or approved disk CSD differs
- **THEN** the comparison stops before running the engine and never uses project commands, devices or saved output paths
