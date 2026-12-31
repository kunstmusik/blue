## ADDED Requirements

### Requirement: Coordinate shared routing and automation edits

Shared playback SHALL preserve each automation owner across a compatible routing change and prevent a stale result or manual preview from taking ownership.

#### Scenario: Point edit during adoption

- **WHEN** a point changes while a compatible independent route is pending
- **THEN** the latest eligible curve reaches the correct site after adoption and its duplicate starts manual

#### Scenario: Ownership change

- **WHEN** a user releases or removes an automated site and undoes the change
- **THEN** the graph either adopts a validated transition or preserves its confirmed state with an explicit wait and no partial retargeting
