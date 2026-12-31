## ADDED Requirements

### Requirement: Selected code capture and project insertion

Blue SHALL capture selected code into a detached snippet draft and insert saved snippets in eligible project code editors.

#### Scenario: Selected code

- **WHEN** an eligible selection is captured
- **THEN** its exact text seeds an unsaved draft and source content stays intact

#### Scenario: Changed destination

- **WHEN** the selected code, project or editor changes before insertion
- **THEN** the stale operation cannot replace the new selection
