## ADDED Requirements

### Requirement: Keep sounding Subchannel writers separate from saved edits

The desktop SHALL distinguish a Subchannel still referenced by authored code from one required only by running code.

#### Scenario: A project contains a named writer

- **WHEN** a composer attempts to remove a Subchannel referenced by a known authored output or compiled bus alias
- **THEN** the action is refused without changing history or routing

#### Scenario: Correct and save while the old writer still sounds

- **WHEN** the composer removes the reference in source, removes the destination and saves a copy while the prior writer is still installed
- **THEN** the saved copy reflects the corrected project and the running writer keeps its destination
- **AND** a new performance of the reopened copy uses the corrected routing
