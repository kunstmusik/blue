## ADDED Requirements

### Requirement: Keep editing targets reachable under in-window menus

The desktop SHALL account for the in-window menu when sizing the Score and wrapped controls. Compact spacing SHALL preserve keyboard access.

#### Scenario: Constrained window

- **WHEN** the menu and compact transport share a short window
- **THEN** the visible menu remains keyboard accessible and the focused note can be selected at maximum application zoom

#### Scenario: Wrapped controls

- **WHEN** a third row contains All Notes Off and space is constrained
- **THEN** the visible actions fit in the toolbar and the Score remains reachable
