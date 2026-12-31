## ADDED Requirements

### Requirement: Confirm the shared playback clock for Mixer automation

The shared host SHALL require compatible automation, route and handoff capabilities before installing a new route curve. The confirmed writer SHALL use the shared Score transport beat across parked and advancing states.

#### Scenario: A sustained Clip with Score joining

- **WHEN** a shared Send has a nonconstant curve and a held Clip continues before, during and after Score transport movement
- **THEN** the channel follows the project position and releases to the stored amount without restarting the Clip

#### Scenario: Incompatible session

- **WHEN** a required capability or the current control identity is absent
- **THEN** the host refuses the write without changing the existing route or taking a new clock
