## ADDED Requirements

### Requirement: Prepare single clips for a running graph

Generation SHALL prepare chosen clips for a graph that is already compiled, without running a script. The notes MUST equal those that a full compile of the same project gives.

#### Scenario: Same instruments

- **WHEN** a clip changed and the instruments, Tracks and tempo that it uses are those of the running graph
- **THEN** its new notes and length are returned for its Track

#### Scenario: Changed dependency

- **WHEN** a clip uses an instrument, Track or tempo that differs from the running graph
- **THEN** it is refused with a reason that names the clip, and other clips are still prepared
