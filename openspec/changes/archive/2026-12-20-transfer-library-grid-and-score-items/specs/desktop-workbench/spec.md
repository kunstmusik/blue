## ADDED Requirements

### Requirement: Clip transfers in the workbench

The Clips panel SHALL support clip transfers through project-scoped controls. Transfer eligible library SoundObjects and root Track placements to bins, move or copy bins, and place clips and finite scene passes back at an explicit Score beat. Reject conflicts before publication.

#### Scenario: Apply clip transfers

- **WHEN** a composer confirms a supported transfer
- **THEN** the independent destination survives save and undo removes the complete transfer

#### Scenario: Reject stale clip transfers actions

- **WHEN** a scene pass collides with authored material or the target changes
- **THEN** no partial placement or displaced material is published
