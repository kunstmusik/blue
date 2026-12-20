## ADDED Requirements

### Requirement: Managed virtual MIDI input

The desktop SHALL bind managed notes to the active performance and never reroute a release after a target change.

#### Scenario: Play and release

- **WHEN** an eligible keyboard press is released
- **THEN** the matching voice ends and other held voices continue

#### Scenario: Decline unavailable playback

- **WHEN** project audio is unavailable
- **THEN** the keyboard cannot report a successful attack or claim a device

#### Scenario: End a performance

- **WHEN** an input owner is retired
- **THEN** pending notes cannot sound in the next performance

#### Scenario: Retire physical input

- **WHEN** the user explicitly connects a macOS MIDI source and later hides the panel, changes project or uses All Notes Off
- **THEN** the old connection cannot replay queued packets into the next performance and the user must reconnect
