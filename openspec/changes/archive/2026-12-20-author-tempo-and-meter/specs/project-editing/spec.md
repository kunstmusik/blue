## ADDED Requirements

### Requirement: Project timing edits

The document SHALL support validated tempo and meter changes with stable placement identity and reversible timing.

#### Scenario: Meter changes

- **WHEN** an authored meter is changed
- **THEN** existing beat positions remain stable and undo restores the authored timing

#### Scenario: Performed time

- **WHEN** tempo points are edited and reloaded
- **THEN** the chosen curves and enabled state determine performed time

#### Scenario: Invalid timing

- **WHEN** an edit has malformed entries or an expired target
- **THEN** no partial timing or history changes are published
