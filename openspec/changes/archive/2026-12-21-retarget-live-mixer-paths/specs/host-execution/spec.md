## ADDED Requirements

### Requirement: Managed send routing revisions

Blue SHALL retarget an eligible send between installed return destinations with graph validation.

#### Scenario: Reroute

- **WHEN** an installed send targets another compatible return
- **THEN** its contribution reaches the selected destination

#### Scenario: Feedback

- **WHEN** a candidate would close a feedback loop
- **THEN** the running graph stays intact and a valid retry is possible
