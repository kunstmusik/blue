## ADDED Requirements

### Requirement: BlueSynthBuilder performance editing

The document SHALL expose typed interface data and support reversible instrument control edits and preset recall. A change MUST preserve the owning assignment, unrelated values and automation identities.

#### Scenario: Change a bound control

- **WHEN** a valid value is submitted for a nested control
- **THEN** the widget and its fixed binding agree after save and reload, the next generation uses the change and undo restores the original state

#### Scenario: Recall an authored preset

- **WHEN** a compatible preset is selected
- **THEN** accepted settings and the selected preset change together, and undo and redo restore their exact states

#### Scenario: Reject a conflicting write

- **WHEN** the target is stale, a binding is ambiguous, a member is invalid or a value is under automation
- **THEN** the edit fails before any part is published, preserving the prior revision and redo history
