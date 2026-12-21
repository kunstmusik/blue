## ADDED Requirements

### Requirement: Media utility panels

The desktop SHALL provide on-demand local file inspection and preview without modifying project history.

#### Scenario: Open a media file

- **WHEN** a supported file is chosen from the directory tree
- **THEN** reveal its existing tool in the owning project without duplicating a panel

#### Scenario: Inspect a SoundFont

- **WHEN** the selected file has valid SoundFont metadata
- **THEN** list its instruments and presets with the relevant indices and copy commands

#### Scenario: Preview a recording

- **WHEN** a supported recording is opened
- **THEN** show its waveform and metadata, support seeking and release preview on teardown

#### Scenario: Replace a selection

- **WHEN** an earlier file finishes loading after a newer selection
- **THEN** ignore the stale result and preserve the current view
