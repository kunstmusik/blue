## ADDED Requirements

### Requirement: Clip grid authoring in the workbench

The Clips panel SHALL support clip grid authoring through project-scoped controls. Create, update, reorder, duplicate and delete scenes. Edit launch defaults, toggle empty and Stop cells and create, rename, recolor, duplicate and clear clips. Edit GenericScore text. Preserve authored IDs on moves and undo, allocate fresh IDs for copies and validate occupancy before replacement.

#### Scenario: Apply clip grid authoring

- **WHEN** a composer edits a bin or reorders scenes
- **THEN** the revised grid survives save and reload and undo restores the prior contents and identities

#### Scenario: Reject stale clip grid authoring actions

- **WHEN** an old target or invalid draft is submitted
- **THEN** the project and redo branch remain intact
