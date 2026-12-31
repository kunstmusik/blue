## ADDED Requirements

### Requirement: Score TrackerObject Freeze command

The Score menu SHALL expose Freeze for eligible TrackerObjects using the same project-owned batch and explicit media authorization as other eligible sources.

#### Scenario: Return to the tracker

- **WHEN** a composer freezes a selected grid and undoes the edit
- **THEN** the original placement and grid are available to the editor again with the prior dirty state

#### Scenario: Reject invalid generation

- **WHEN** a selected grid cannot generate a valid render
- **THEN** the batch leaves authored data and existing media unchanged
