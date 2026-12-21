## ADDED Requirements

### Requirement: AudioClip waveform framing and detail

Blue SHALL show the authored waveform viewport at nominal zoom and retain access to the observed source recording.

#### Scenario: Inspect an explicitly bounded Track excerpt

- **WHEN** a composer opens an excerpt with an authored audio duration or a legacy excerpt end
- **THEN** the initial waveform uses the correct nominal range and draws source peaks with a ruler sized for the available viewport
- **AND** zooming out can reveal the rest of the verified recording without a project edit

#### Scenario: Inspect a short recording

- **WHEN** the complete WAV fits the bounded waveform scan
- **THEN** the waveform retains local extrema at an increased peak density and reduces them to a bounded number of visible draw columns
