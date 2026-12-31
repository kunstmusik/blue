## ADDED Requirements

### Requirement: Live Space authoring and Score clipboard

Blue SHALL support shared single-object clipboard actions and typed Live Space cell edits with fresh identities and reset trigger state.

#### Scenario: Paste

- **WHEN** a compatible object is pasted into a live cell
- **THEN** the copy has independent identity and starts disabled

#### Scenario: Cut

- **WHEN** the user cuts an occupied cell
- **THEN** one Undo restores the source and its bindings
