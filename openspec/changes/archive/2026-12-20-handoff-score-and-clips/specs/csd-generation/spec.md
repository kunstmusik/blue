## ADDED Requirements

### Requirement: Score and Clips handoff contract

The project SHALL support score and clips handoff with validated project identities. Use the same compiled revision for eligible fixed synth events and Clips. Apply commands through the existing shared transport and require native proof of active sources. Preserve ordinary playback for unsupported graphs before publication. Distinguish Track Stop from Return and end the session on project Stop.

#### Scenario: Apply score and clips handoff

- **WHEN** a playing Track switches to a clip and returns
- **THEN** other Tracks keep playing and the returning Track follows the Score clock without restart

#### Scenario: Reject stale score and clips handoff actions

- **WHEN** a reply belongs to an earlier performance
- **THEN** it cannot update a newer run or revive a stopped source
