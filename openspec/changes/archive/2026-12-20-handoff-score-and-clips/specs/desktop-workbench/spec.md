## ADDED Requirements

### Requirement: Score and Clips handoff in the workbench

The Clips panel SHALL support score and clips handoff through project-scoped controls. Launch over a playing Score and return to Score at the running position. Support starting from Clips and joining the Score on the same owner. Verify cancellation, replay and explicit failure.

#### Scenario: Apply score and clips handoff

- **WHEN** a playing Track switches to a clip and returns
- **THEN** other Tracks keep playing and the returning Track follows the Score clock without restart

#### Scenario: Reject stale score and clips handoff actions

- **WHEN** a reply belongs to an earlier performance
- **THEN** it cannot update a newer run or revive a stopped source
