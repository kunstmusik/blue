## ADDED Requirements

### Requirement: Frozen Score waveform overlays

Blue SHALL offer an authorized, bounded waveform preview of the active Frozen wrapper's recording without changing the project or consulting its private original.

#### Scenario: View a Frozen recording

- **WHEN** a matching mono or stereo WAV is available under the project audio grant
- **THEN** draw its channel peaks inside the placement at the current zoom, starting at source zero and clipping at the earlier of the recording or placement end
- **AND** preserve selection, authored color, label, input and Unfreeze behavior even without any Track

#### Scenario: Recover a missing or replaced recording

- **WHEN** the recording is unavailable or has incompatible channels
- **THEN** keep the placement usable without misleading peaks
- **AND** allow a single authorized placement to refresh an external replacement without adding history

#### Scenario: Supersede the observation

- **WHEN** a refresh, repair, grant change, Unfreeze, history transition or project replacement retires a waveform request
- **THEN** a stale reply cannot repopulate the current preview or change saved data
