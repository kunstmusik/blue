## ADDED Requirements

### Requirement: LineObject and ZakLineObject editors

The desktop SHALL support direct Score authoring of LineObject and ZakLineObject through typed reversible edits.

#### Scenario: Edit a curve

- **WHEN** a user moves a point and releases it on an eligible line
- **THEN** apply one validated change retaining line identity and endpoint constraints

#### Scenario: Cancel an edit

- **WHEN** a gesture is cancelled or a stale editor publishes a change
- **THEN** leave the committed curve and redo branch unchanged

#### Scenario: Edit a Zak line

- **WHEN** the channel or space is edited
- **THEN** retain the other definitions and preserve the channel through save and reload
