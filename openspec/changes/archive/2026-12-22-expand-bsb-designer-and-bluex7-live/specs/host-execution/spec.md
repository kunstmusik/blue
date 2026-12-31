## ADDED Requirements

### Requirement: BlueX7 values on a running performance

A performance SHALL accept manual writes to compiled BlueX7 parameter channels under the ordered delivery rules of other manual controls.

#### Scenario: Atomic voice

- **WHEN** a complete voice of 151 values is delivered
- **THEN** the engine receives one batch and either all values or none take effect

#### Scenario: Audible result

- **WHEN** an active-note value and a next-note value change on Blue Engine
- **THEN** captured audio shows the first on the held note and the second only from the next note
