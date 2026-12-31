## ADDED Requirements

### Requirement: Bound redraw work for transport and generated code

The desktop SHALL isolate stationary transport updates from unnecessary Score work and SHALL avoid rebuilding hidden generated editors on committed changes. Visible results SHALL correspond to the current project and playback position.

#### Scenario: Progress without scrolling

- **WHEN** the player advances with a stationary viewport
- **THEN** the position advances without rebuilding the score projection or recreating visible rows

#### Scenario: Reveal

- **WHEN** several edits occur while Generated CSD is hidden
- **THEN** reveal shows only the latest current result without replaying old updates

#### Scenario: Gestures

- **WHEN** scroll, zoom or a document change invalidates a drag
- **THEN** a stale release cannot change committed state
