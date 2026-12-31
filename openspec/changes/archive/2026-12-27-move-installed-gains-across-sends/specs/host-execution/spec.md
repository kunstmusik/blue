## ADDED Requirements

### Requirement: Move installed manual gains across a Send

In qualified ordinary Score playback the host SHALL retain each installed manual gain and its independent control bindings when moving it between Master Post and source Pre or across a Send on source Pre. Playback SHALL follow the confirmed order without restarting.

#### Scenario: Change only execution order

- **WHEN** a gain moves from before a Send to after it with all values unchanged
- **THEN** the Send takes the input at its new position upon adoption, the main path still uses the gain and Master runs last
- **AND** Undo and Redo restore the appropriate order and keep the processor identity

#### Scenario: Protect the destination and bindings

- **WHEN** an unsupported move or stale control targets the processor
- **THEN** no unconfirmed placement or value can take effect
- **AND** a confirmed new handle can still adjust the correct gain
