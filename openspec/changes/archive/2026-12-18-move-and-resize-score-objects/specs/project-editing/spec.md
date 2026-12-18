## ADDED Requirements

### Requirement: Moving and resizing a score placement

A composer SHALL be able to move one placed GenericScore within a sound layer and resize it from either edge. Undo MUST restore the original time values, selection identity and generated content.

#### Scenario: Equal names

- **WHEN** a composer moves one of two identically named phrases and undoes the move
- **THEN** the other placement is unchanged throughout and the first returns to its original position

#### Scenario: Resize

- **WHEN** a valid edge drag ends
- **THEN** one history entry changes the span and leaves the opposite edge fixed within the authored time resolution

#### Scenario: Interrupted edit

- **WHEN** the gesture is cancelled or its document changes
- **THEN** the preview disappears without committing a stale placement
