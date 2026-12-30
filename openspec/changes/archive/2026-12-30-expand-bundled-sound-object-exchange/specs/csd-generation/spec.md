## MODIFIED Requirements

### Requirement: Reviewed example edit exchange

Portable verification SHALL compare complete canonical XML and repeated realtime and disk CSD against live TypeScript for separately authored changes to reviewed examples on native Rust, Node WASM and Chromium WASM.

#### Scenario: Edited round trip

- **WHEN** TypeScript edits one Score placement in a disposable mixer.blue or blueLiveMidi.blue copy and Rust edits another
- **THEN** undo, redo and reload preserve the expected saves, both edits affect each generation profile, TypeScript reopens the returned project with matching output and reversing the two edits restores the original canonical save

#### Scenario: Instrument edits across the SoundObject examples

- **WHEN** TypeScript changes instrument 1 in a disposable lineObject2.blue or pianoRoll.blue copy and Rust changes instrument 2
- **THEN** Undo, Redo and reload retain the expected XML, instrument identities within the edit session and canonical diagnostics
- **AND** both edits change each CSD profile, TypeScript regenerates the returned result and reversing both edits restores the original canonical XML

#### Scenario: Example drift

- **WHEN** any reviewed source digest differs
- **THEN** the exchange stops before any reviewed example reaches reference generation, identifies the affected path and never updates the original inputs or generation manifest

### Requirement: Reviewed example exchange offline audio

The opt-in comparison SHALL check both authored handoffs for mixer.blue, blueLiveMidi.blue, lineObject2.blue and pianoRoll.blue against live TypeScript using native Rust and Node WASM disk CSD, separately from application playback.

#### Scenario: Two successive edits

- **WHEN** the verified level edit and returned timing edit are rendered offline
- **THEN** each handoff matches the complete TypeScript stereo PCM at the expected rate and duration, both channels are active, and each edit changes the expected audio relative to its predecessor

#### Scenario: Two instrument gain changes

- **WHEN** the verified instrument edits are rendered offline
- **THEN** each edited handoff matches the complete TypeScript stereo PCM at the expected rate and duration
- **AND** each LineObject edit halves its isolated voice and preserves the other isolated voice, while each PianoRoll edit halves the stereo signal again

#### Scenario: Unexpected execution input

- **WHEN** a reviewed source digest, canonical exchange, generated profile or approved disk CSD differs
- **THEN** the comparison stops before running the engine and never uses project commands, devices or saved output paths
