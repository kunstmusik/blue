## ADDED Requirements

### Requirement: Modal project CSD inspection

The desktop SHALL present generated project CSD only through explicit screen inspection dialogs. Generated CSD MUST NOT appear as a dockable, floating or restorable panel or Window command.

#### Scenario: Project views

- **WHEN** a project opens in the default layout
- **THEN** an editable project starts on Score and a read-only project starts on Project Properties with diagnostics available
- **AND** opening either view grants no additional permissions

#### Scenario: Generate to screen

- **WHEN** the user requests a disk or realtime CSD on screen
- **THEN** the existing modal shows the current result or error, and closing it leaves the project layout and playback unchanged

#### Scenario: Restore old tabs

- **WHEN** an older layout contains the retired panel
- **THEN** the desktop keeps usable panels without showing the retired tab or leaving an empty initial read-only workspace

#### Scenario: Standalone CSD

- **WHEN** a standalone CSD is opened
- **THEN** its editable source, undo history and playback actions remain available

## MODIFIED Requirements

### Requirement: Bound redraw work for transport and generated code

The desktop SHALL isolate stationary transport updates from unnecessary Score work and SHALL keep project edits independent of the modal CSD editor. Visible results SHALL correspond to the current project and playback position.

#### Scenario: Progress without scrolling

- **WHEN** the player advances with a stationary viewport
- **THEN** the position advances without rebuilding the score projection or recreating visible rows

#### Scenario: Reveal

- **WHEN** a user requests realtime CSD after several committed edits
- **THEN** the dialog shows the current result without replaying earlier updates

#### Scenario: Gestures

- **WHEN** scroll, zoom or a document change invalidates a drag
- **THEN** a stale release cannot change committed state
