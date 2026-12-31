## ADDED Requirements

### Requirement: Original audio bin preparation

Preparation SHALL describe one eligible bounded Original WAV excerpt on its Track with finite frame and launch bounds independent of filesystem access.

#### Scenario: Wrong profile

- **WHEN** a bin needs stretching, looping or an unsupported channel layout
- **THEN** preparation refuses that bin explicitly without losing its saved settings
