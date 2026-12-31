## ADDED Requirements

### Requirement: Retain installed automation sites in a routing proposal

An ordinary Score MAY propose a routing change around eligible automation. The projection SHALL identify every required dynamic control and allow comparison of its attachment to the last confirmed graph. It SHALL NOT grant an automation writer or an engine acknowledgement.

#### Scenario: Add a parallel path

- **WHEN** a separate Subchannel or Send is added while an eligible curve is enabled
- **THEN** the resolved proposal carries the original target, private slot, incarnation and unchanged attachment for host validation

#### Scenario: A different attachment

- **WHEN** the active Send moves or its source or destination is replaced, or the output of an automated Subchannel changes
- **THEN** the proposal cannot attest that the same site survived, even if a name or physical slot is reused
