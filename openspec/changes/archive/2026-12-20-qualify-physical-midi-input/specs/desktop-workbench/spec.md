## ADDED Requirements

### Requirement: Opt-in native MIDI device adapter

The desktop SHALL keep native MIDI discovery opt-in and deliver notes only for an explicitly connected device in a qualified project session.

#### Scenario: Open the panel

- **WHEN** a project opens MIDI Input
- **THEN** no scan or connection occurs until requested

#### Scenario: Lose a device

- **WHEN** a source is lost, a callback overflows or a run is replaced
- **THEN** the retired input cannot deliver new notes, held voices release and reconnect requires explicit action

#### Scenario: Unqualified backend

- **WHEN** the target cannot reliably detect loss or support managed audio
- **THEN** the application explains the limitation and does not start an unsafe session
