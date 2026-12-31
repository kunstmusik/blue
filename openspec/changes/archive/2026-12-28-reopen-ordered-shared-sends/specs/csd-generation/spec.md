## ADDED Requirements

### Requirement: Preserve several saved Sends on a shared tap

The shared Mixer SHALL accept supported manual Send chains within available capacity while retaining their original order and independent controls.

#### Scenario: Reopen a tap with repeated destinations

- **WHEN** a supported project has more than one manual Send on a single tap
- **THEN** reopened Sends retain their distinct identities and destinations in authored order
- **AND** an adjustment to one Send does not address another Send to the same destination

#### Scenario: Preserve disabled and silent Sends

- **WHEN** an eligible chain contains disabled and enabled zero-level entries
- **THEN** the graph preserves the difference and the remaining gate bindings still reach their correct owners
