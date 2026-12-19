## ADDED Requirements

### Requirement: BlueSynthBuilder performance controls

The performance surface SHALL route each editable widget through typed project history using the measured control geometry and preserve authored dimensions across edits.

#### Scenario: Adjust a continuous or discrete value

- **WHEN** a performer changes a slider, bank member, XY pad, checkbox or menu choice
- **THEN** the correct stable widget changes with its resolution and automation restrictions, and a drag makes at most one undo step

#### Scenario: Enter text and paths

- **WHEN** a performer commits a text or file value
- **THEN** the stored change is reversible, and cancelling a draft or returning from a stale dialog cannot retarget a control

#### Scenario: Edit a curve

- **WHEN** a performer edits an unlocked line
- **THEN** valid points remain ordered and respect linked and pinned endpoints, while locked lines cannot change
