## ADDED Requirements

### Requirement: Cumulative composition and recovery

The desktop composition study SHALL check the reopened authored state against earlier history and verify playback and output independently of the saved flag.

#### Scenario: Render after returning to a saved state

- **WHEN** the composer authors a nested study, saves, edits, undoes to clean and reopens
- **THEN** the playback and disk checks use that reopened study and cancellation leaves the prior output intact
