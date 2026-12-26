## ADDED Requirements

### Requirement: Panel and authored editor visual checks

The desktop SHALL preserve access to panel controls and respect authored BSB geometry independently of its chrome. Visual evidence SHALL identify the state inspected and unresolved gaps.

#### Scenario: Compare a panel

- **WHEN** a route is evaluated at both reference sizes
- **THEN** the audit distinguishes visual differences, absent content and untested interactions

#### Scenario: Nested authored controls

- **WHEN** a BSB group includes child bounds beyond its configured dimensions
- **THEN** its effective geometry accounts for the children and padding and remains consistent with hit testing after zoom
