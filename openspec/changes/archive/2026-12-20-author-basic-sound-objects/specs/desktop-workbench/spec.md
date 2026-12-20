## ADDED Requirements

### Requirement: Comment, AudioFile and External score editors

The desktop SHALL expose Comment, External and AudioFile creation and editing through the Score and project history.

#### Scenario: Edit text

- **WHEN** a valid Comment or External text edit is applied
- **THEN** preserve its content and identity across undo, redo and XML reload without executing a new external process

#### Scenario: Browse for audio

- **WHEN** a source is chosen for the same AudioFile and revision
- **THEN** apply the path and object name together, preserving duration and Csound post code

#### Scenario: Reject a stale reply

- **WHEN** the target or project has changed before the chooser completes
- **THEN** make no change to either object
