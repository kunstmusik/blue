## ADDED Requirements

### Requirement: Project workspace without prototype panels

The desktop SHALL open editable scores without prototype panels and preserve project diagnostics.

#### Scenario: Open a project

- **WHEN** an editable project opens with a fresh layout
- **THEN** Score and Project Properties are present without Project details or a default Generated CSD tab

#### Scenario: Restore a saved layout

- **WHEN** an old layout includes retired identifiers
- **THEN** retain surviving panel identities and avoid empty frames

#### Scenario: Inspect output

- **WHEN** a project has warnings or a standalone source has parser status
- **THEN** make that information available in Output
