## ADDED Requirements

### Requirement: BlueSynthBuilder preset authoring

The document SHALL validate reversible preset management commands against the current assignment and its named controls.

#### Scenario: Capture and recall settings

- **WHEN** the user captures a control state, changes it and recalls the preset
- **THEN** the saved preset values and selected ID survive history replay and reopen

#### Scenario: Organize preset folders

- **WHEN** the user moves, copies or deletes an entry
- **THEN** existing identities and unaffected selections survive, copies use fresh IDs, and invalid destinations produce no partial edits
