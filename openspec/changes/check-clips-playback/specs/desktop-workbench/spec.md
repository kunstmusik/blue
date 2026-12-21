## ADDED Requirements

### Requirement: Check Playback for a selected scene or occupied cell

Blue SHALL check Playback for a selected scene or occupied cell.

#### Scenario: Scoped workspace action

- **WHEN** the composer chooses to select Check Playback for an occupied cell or scene while standalone
- **THEN** Blue SHALL report the selected target’s native launcher compatibility without starting audio
- **AND** Blue SHALL discard a superseded result when its document, selection or frame changes
