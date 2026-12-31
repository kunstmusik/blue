## ADDED Requirements

### Requirement: Batch Freeze artifact publication

Blue SHALL toggle eligible ScoreObjects together through the Score menu, staging all required new media before committing the project change.

#### Scenario: Mixed selection

- **WHEN** a selection contains sources and frozen objects
- **THEN** only the sources require new recordings

#### Scenario: Partial output

- **WHEN** one item completes before another fails
- **THEN** the batch releases its temporary recordings without publishing changes

#### Scenario: Retained audio

- **WHEN** a user undoes a completed operation
- **THEN** published recordings remain available for redo or a saved version
