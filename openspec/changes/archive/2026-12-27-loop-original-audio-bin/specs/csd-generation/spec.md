## MODIFIED Requirements

### Requirement: Original audio bin preparation

Preparation SHALL describe one eligible bounded Original WAV excerpt on its Track with finite frame and launch bounds independent of filesystem access. A Loop cell SHALL repeat the same finite event at its excerpt duration. A One Shot cell SHALL play it once.

#### Scenario: Wrong profile

- **WHEN** a bin needs stretching, unbounded source wrapping or an unsupported channel layout
- **THEN** preparation refuses that bin explicitly without losing its saved settings

#### Scenario: Loop duration

- **WHEN** a looping bin spans fewer than two control periods or a fractional number of control periods
- **THEN** Check Playback and launch reject the period before requesting media and identify the whole-block requirement. This restriction does not apply to One Shot
