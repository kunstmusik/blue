## ADDED Requirements

### Requirement: Follow the audible mono Track layout during ordinary playback

The eligible ordinary live routing companion SHALL preserve a verified mono Track pan law until a stereo processor becomes active, and use the stereo law while either insert site still reports stereo processing.

#### Scenario: Add the first eligible stereo gain

- **WHEN** the engine adopts a first compatible Pre or Post stereo gain on an eligible mono Track
- **THEN** the Track panner uses its stereo law for the adopted block and the Master smooths the topology transition
- **AND** the original gate and meter stages remain downstream of that panner

#### Scenario: Retire the last stereo insert

- **WHEN** the last stereo gain is retired
- **THEN** the stereo law remains in effect through the fade and the mono law resumes when the engine reports no active stereo insert

#### Scenario: Reject unsupported scope

- **WHEN** the panned startup or proposed rack lacks the required mono proof or contains an unsupported change
- **THEN** the new companion does not authorize that insertion
