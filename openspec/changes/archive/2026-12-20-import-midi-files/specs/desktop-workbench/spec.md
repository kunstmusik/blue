## ADDED Requirements

### Requirement: Standard MIDI file import

The desktop SHALL import supported standard MIDI files into an independent unsaved project.

#### Scenario: Import MIDI

- **WHEN** the user confirms a valid positive PPQ sequence
- **THEN** the notes keep track and channel identity, timing, pitches and velocities through save and reload

#### Scenario: Cancelled import

- **WHEN** the user cancels the picker or conversion
- **THEN** the source and current project are untouched
