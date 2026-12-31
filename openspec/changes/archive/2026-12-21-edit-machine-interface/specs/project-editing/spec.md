## ADDED Requirements

### Requirement: Placement-owned Machine BSB operations

Blue SHALL apply interface and preset edits atomically to one Machine through typed project history. An automated value gesture requires an explicit normalized phase.

#### Scenario: Coincident points

- **WHEN** a control writes at a phase containing multiple points
- **THEN** the last point takes the constrained value and earlier points remain unchanged

#### Scenario: Invalid gesture

- **WHEN** a phase is out of range or supplied for a structural edit
- **THEN** the document, revision and history remain unchanged

#### Scenario: Independent authoring flags

- **WHEN** a user toggles Interface Edit Mode
- **THEN** history and XML preserve the graphic interface flag without changing Edit Code
