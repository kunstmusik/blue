## ADDED Requirements

### Requirement: Project markers and snap controls

The score SHALL support adding, moving, renaming and removing project markers and setting snap enablement, snap value and marker visibility. A committed change MUST survive XML reload and reverse as one desktop history entry.

#### Scenario: Drag one marker

- **WHEN** a composer releases a marker after multiple pointer moves
- **THEN** only that marker moves and undo restores its original authored time

#### Scenario: Cancel a drag

- **WHEN** a gesture loses its editing context or is cancelled
- **THEN** the canonical project and the history remain unchanged

#### Scenario: Choose a grid

- **WHEN** the composer enables snapping and selects a grid value
- **THEN** the ruler uses that grid and the project retains both settings
