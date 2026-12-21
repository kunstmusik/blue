## ADDED Requirements

### Requirement: Arrangement additions and transfer destinations

Blue SHALL preserve the observed assignment order, numbering, identity and reference rules when adding, pasting or importing into the Orchestra.

#### Scenario: No available slot

- **WHEN** a paste requires a numeric ID between contiguous assignments
- **THEN** the operation fails without changing the destination or clipboard

#### Scenario: Import at an anchor

- **WHEN** a valid import targets an existing row
- **THEN** the new row has an independent identity and undo restores the previous order
