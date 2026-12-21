## ADDED Requirements

### Requirement: BSB group and text bounds

Blue SHALL compare rendered and configured bounds for nested groups including padding, title, controls, banks, zoom and hit testing.

#### Scenario: Nested groups

- **WHEN** a control exceeds its configured group
- **THEN** all ancestors reserve the child extent with padding and preserve the control hit boundary

#### Scenario: Mixed caption

- **WHEN** a native or missing family occurs beside another styled run
- **THEN** the next run starts at the previous run's actual advance
