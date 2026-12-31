## ADDED Requirements

### Requirement: Cross-Track AudioClip placement

Blue SHALL support one undoable cross-Track AudioClip placement and preserve the authored excerpt and fades.

#### Scenario: Move

- **WHEN** a clip moves between eligible Score Tracks
- **THEN** the existing clip identity follows the new placement

#### Scenario: Undo

- **WHEN** the placement is undone
- **THEN** the original interleaving, routing and timing are restored

#### Scenario: Cancellation

- **WHEN** an invalid or stale gesture finishes
- **THEN** neither Track receives a partial edit
