## ADDED Requirements

### Requirement: Clip grid authoring contract

The project SHALL support clip grid authoring with validated project identities. Use Track order and stable scene and bin identities, keep selection and drafts local and publish one command through ProjectHistory. Adding a Track uses the existing Score operation. Use Score editors and explicit transfers for other payload editing. Keep launching separate.

#### Scenario: Apply clip grid authoring

- **WHEN** a composer edits a bin or reorders scenes
- **THEN** the revised grid survives save and reload and undo restores the prior contents and identities

#### Scenario: Reject stale clip grid authoring actions

- **WHEN** an old target or invalid draft is submitted
- **THEN** the project and redo branch remain intact
