## ADDED Requirements

### Requirement: Paste a project effect before a Mixer entry

The portable Mixer SHALL support an independent effect copy immediately before a required destination entry in the specified channel and tap in one reversible edit. It SHALL reject invalid destinations and retain existing after-anchor and append semantics.

#### Scenario: Insert before the first entry

- **WHEN** a valid transfer targets the first entry by identity
- **THEN** the copy precedes that entry with fresh identities and Undo and Redo restore the original and copied order respectively

#### Scenario: Invalid before-anchor

- **WHEN** a before-anchor is absent, missing or belongs to another chain
- **THEN** the request fails without changing project data, identities, revision or history

#### Scenario: Address the same interior boundary from either side

- **WHEN** a copy is placed before an interior entry or after its immediate predecessor
- **THEN** the same ordered dependency proof is available for a qualifying subsequent move, group and removal
- **AND** before-first placement cannot initiate a middle-insertion proof

#### Scenario: Paste before a row on a disjoint chain during an ordered dependency

- **WHEN** an eligible single effect copy targets the first or an interior entry on a disjoint chain after the blocked group
- **THEN** the independent projection includes the copy at the requested index with its authored identity
- **AND** correction or removal of the blocker preserves that copy and its neighbors
