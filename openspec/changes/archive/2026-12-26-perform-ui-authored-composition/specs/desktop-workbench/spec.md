## ADDED Requirements

### Requirement: Perform the UI-authored composition

Blue SHALL verify playback and offline rendering in the same desktop session that created, saved and reopened the cumulative composition through its controls. The check SHALL retain the authored tempo change and distinguish simulated input, injected test conditions, measured audio and physical observations.

#### Scenario: Stop and replay the reopened project

- **WHEN** the composer starts playback, stops after progress and starts again
- **THEN** the stopped run retires before replay and replay finishes with measured stereo signal

#### Scenario: Render the authored events

- **WHEN** the composer renders the reopened composition to a new WAV
- **THEN** the file has the expected channels, sample rate, duration, pitches and silent intervals across the tempo change

#### Scenario: Cancel before publication and retry

- **WHEN** a competing file appears during another render and the composer cancels before publication
- **THEN** the worker retires, removes its staging files and preserves the competing file and prior WAV
- **AND** retrying to a fresh path produces the expected sound with the same clean project and unchanged saved bytes
