## ADDED Requirements

### Requirement: User library drag readiness and independent Copy

The desktop SHALL give immediate feedback when dragging a user library item and SHALL resolve that gesture only once. Copy SHALL remain available for eligible saved items without waiting for hover. Neither operation SHALL block the UI on a storage read.

#### Scenario: Drag before the item is ready

- **WHEN** a composer starts dragging an item before its saved contents are available
- **THEN** the drag explains how to retry or use Copy and cannot insert anything even if the read finishes before release
- **AND** a new drag after a successful read can carry the named item to an eligible destination

#### Scenario: Return to an earlier row

- **WHEN** a composer hovers a first item, a second item and the first again while earlier reads are outstanding
- **THEN** an obsolete reply cannot replace the current preparation or supply the new gesture

#### Scenario: Copy while hovering elsewhere

- **WHEN** a composer requests Copy for an eligible item without a prepared payload and hovers another row
- **THEN** the panel shows progress and only the requested saved item can complete that Copy
- **AND** the completed independent copy survives a later refresh

#### Scenario: Cancel, supersede or fail a read

- **WHEN** the composer cancels a pending Copy with Escape, a newer clipboard action supersedes it or the read fails
- **THEN** the old request cannot publish late, expose an older local paste or overwrite the newer clipboard
- **AND** pending feedback clears and a current failure gives actionable guidance

#### Scenario: Invalidate a source

- **WHEN** the source becomes hidden, retires, loses its valid store or acquires a conflicting draft before publication
- **THEN** neither an invalidated drag nor an obsolete pending read can transfer the item
- **AND** the original, pending edits and project history remain intact

#### Scenario: Select a resource with an interactive preview

- **WHEN** selecting a library item reveals an instrument, effect or note editor alongside the focused tree
- **THEN** Copy and row navigation remain available to the tree until focus moves to the editor

#### Scenario: Stop a gesture or encounter another writer

- **WHEN** Escape cancels an in-progress library drag or Blue learns of a change to its backing store before drop or pending Copy completes
- **THEN** no obsolete transfer can publish and a completed independent copy remains usable

#### Scenario: Insert a disabled effect from the library

- **WHEN** a saved user effect has a disabled flag
- **THEN** dragging it to a Mixer insert enables it just like library Paste
- **AND** copying an existing project insert by dragging preserves its authored bypass state
