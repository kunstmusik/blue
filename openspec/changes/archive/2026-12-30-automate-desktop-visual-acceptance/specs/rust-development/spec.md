## ADDED Requirements

### Requirement: Matched desktop visual acceptance

A desktop comparison SHALL identify both source revisions, the populated case, logical sizes, zoom, scale and capture methods. The report MUST reject incomplete or mismatched pairs and record intentional differences.

#### Scenario: Inspect populated project metadata

- **WHEN** the reviewer captures Project Properties at normal and constrained sizes
- **THEN** the report pairs the Title, Author, long Notes and advanced settings views with the same historical fixture

#### Scenario: A frame is missing

- **WHEN** a required view or geometry is missing or inconsistent
- **THEN** verification fails without claiming a matched comparison
