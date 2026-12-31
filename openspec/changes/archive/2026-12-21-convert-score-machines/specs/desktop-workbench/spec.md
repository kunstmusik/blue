## ADDED Requirements

### Requirement: Convert script placements and paste instruments as Machines

Blue SHALL offer guarded conversion of one eligible Python or External placement and paste a copied BlueSynthBuilder instrument as an independent Machine on a compatible layer.

#### Scenario: Script conversion

- **WHEN** the selected placement remains current through confirmation
- **THEN** its script becomes Machine source and no script is executed

#### Scenario: Cancelled conversion

- **WHEN** the confirmation is dismissed or stale
- **THEN** the Score and history remain unchanged

#### Scenario: Instrument transfer

- **WHEN** a BSB instrument is pasted twice
- **THEN** each Machine has independent controls and UDO identities with no new mixer routes
