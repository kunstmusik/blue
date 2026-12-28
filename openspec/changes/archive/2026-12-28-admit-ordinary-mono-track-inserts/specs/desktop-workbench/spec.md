## ADDED Requirements

### Requirement: Admit a stereo gain on an ordinary mono Track

The desktop SHALL offer the pan-switching companion for eligible ordinary playback with a verified mono Track and preserve the existing writer fallback.

#### Scenario: Commit a stereo gain during a running ordinary Score

- **WHEN** a composer inserts the eligible stereo gain on a verified mono Track
- **THEN** the desktop delivers the new rack through the current Score session and reconciles Undo and Redo
- **AND** the project remains editable if publication is refused

#### Scenario: Preserve existing routing and playback choices

- **WHEN** a scheduled writer is selected or the ordinary companion is ineligible
- **THEN** existing playback and permissions remain in force
- **AND** a dry panned Mixer retains the previously supported routing gestures
