## ADDED Requirements

### Requirement: Retain the writer for a moved Mixer gain

The live Mixer SHALL admit an eligible single stereo gain initially on Master Post only with its matching processor, control, parameter range and binding. Repositioning it SHALL preserve the same live value source and independent channel levels. The live path SHALL decline a conflicting writer, changed definition, ambiguous identity or unsupported placement without redirecting the control.

#### Scenario: Move while adjusting gain

- **WHEN** the qualified gain moves from Master Post to either side of a Send or a compatible Subchannel
- **THEN** only the signal through the confirmed site follows its bound value
- **AND** Undo and Redo retain the same control identity

#### Scenario: Incompatible owner

- **WHEN** a replacement or an unsupported automation change cannot retain that writer
- **THEN** the previous audio graph remains authoritative and the project can be restored or replayed
