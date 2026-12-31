## ADDED Requirements

### Requirement: Launch mixed Clips on one clock

Player SHALL run an eligible mixed scene in one managed audio session with independent Track Stop and shared retirement.

#### Scenario: Mixed repeat and replay

- **WHEN** the user launches a looping instrument with two audio Tracks, stops the instrument and then stops the scene
- **THEN** all three start together, the recordings continue through the instrument Stop, global Stop restores silence and a fresh authorized run can replay the scene
