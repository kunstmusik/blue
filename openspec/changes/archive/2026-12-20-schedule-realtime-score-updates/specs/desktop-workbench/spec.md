## MODIFIED Requirements

### Requirement: Piano roll note movement in the score editor

The desktop SHALL display the selected placed piano roll using its own note dimensions, tuning and snap settings and let the user move one existing note using a transient preview.

#### Scenario: Move a note in the active pane

- **WHEN** a user drags a note across beats and scale degrees and releases over the grid
- **THEN** the editor uses the displayed grid and the authored offset and publishes at most one history entry
- **AND** a committed move supports undo, redo and saving, and invalidates playback unless a verified scheduled session explicitly admits the move

#### Scenario: Cancel a note preview

- **WHEN** a drag loses its current document, revision, selection, geometry, pane or focus, or the user presses Escape or releases outside the grid
- **THEN** the preview is discarded without applying a move or consuming redo

#### Scenario: Distinguish an applied move from a requested move

- **WHEN** a scheduled move is pending, accepted for processing, confirmed applied, rejected or no longer confirmable
- **THEN** the desktop identifies the last confirmed revision separately from the requested edit, reports any failure or uncertainty and offers recovery without a second transport
