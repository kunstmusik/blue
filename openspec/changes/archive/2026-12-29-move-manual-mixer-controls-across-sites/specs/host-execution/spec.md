## MODIFIED Requirements

### Requirement: Move installed manual gains across a Send

In qualified ordinary Score playback the host SHALL retain each installed manual numeric gain and its one or two independent control bindings when moving it between Pre and Post on sources, Subchannels and Master or across a Send at either eligible tap. Playback SHALL follow the confirmed order without restarting.

#### Scenario: Change only execution order

- **WHEN** a gain moves from before a Send to after it with all values unchanged
- **THEN** the Send takes the input at its new position upon adoption, the main path still uses the gain and Master runs last
- **AND** Undo and Redo restore the appropriate order and keep the processor identity

#### Scenario: Protect the destination and bindings

- **WHEN** an unsupported move or stale control targets the processor
- **THEN** no unconfirmed placement or value can take effect
- **AND** a confirmed new handle can still adjust the correct gain

#### Scenario: Move a numeric bank member between roles

- **WHEN** an admitted ordinary stereo Score moves an inserted gain to a new Subchannel whose physical slot follows Master
- **THEN** the gain runs at the chosen tap before Master with the same token and control destinations
- **AND** missing or mismatched physical owners, Sends on Master and unsupported selector placements are rejected before publication
