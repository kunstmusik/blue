## ADDED Requirements

### Requirement: Preserve transformed audition timing

Blue SHALL preserve the authored timing of the selected placements when creating a disposable audition copy through transformed ancestors.

#### Scenario: Scaled children

- **WHEN** an unselected sibling defines a source span
- **THEN** the selected notes keep their original timing

#### Scenario: Repeated children

- **WHEN** a repeat clips or omits the last occurrence
- **THEN** the audition range and generated notes follow the same rule

#### Scenario: Excessive work

- **WHEN** the occurrence budget is exhausted
- **THEN** a diagnostic prevents partial audition
