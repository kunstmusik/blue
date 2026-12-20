## ADDED Requirements

### Requirement: Calibrate and stretch Track audio clips

The desktop SHALL support fitting an authorized finite Track excerpt to beats and changing its playback speed mode through project history.

#### Scenario: Confirm the beat count

- **WHEN** the user fits a valid excerpt
- **THEN** its calibrated duration and speed mode survive undo, redo and reload, with Sync as the initial mode and an existing Re-Pitch choice retained

#### Scenario: Cancel or invalidate

- **WHEN** the user cancels, the selection changes or the project advances before confirmation
- **THEN** the draft cannot change the project

#### Scenario: Render an excerpt

- **WHEN** a calibrated clip plays over a supported constant tempo
- **THEN** Sync preserves pitch and Re-Pitch follows the playback rate while both respect the selected source range
