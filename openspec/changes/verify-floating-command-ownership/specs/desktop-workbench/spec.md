## ADDED Requirements

### Requirement: Floating command ownership

Blue SHALL check command and prompt ownership across detached frames.

#### Scenario: Cancelled prompt

- **WHEN** a detached editor cancels a native prompt
- **THEN** the originating draft survives and the other project is unchanged

#### Scenario: Restoration

- **WHEN** a floating group is restored
- **THEN** the report checks tab order, presentation and single ownership
