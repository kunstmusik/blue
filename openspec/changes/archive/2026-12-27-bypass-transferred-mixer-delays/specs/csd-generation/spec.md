## ADDED Requirements

### Requirement: Preserve delay history on a routed bypass

A qualified transferred delay SHALL run at its confirmed site throughout a bypass fade, pause processing when dry and resume with its retained history. Other strips and Sends MUST keep their owners.

#### Scenario: Resume a bypassed processor

- **WHEN** the enabled processor is bypassed after a transfer and the composer later enables it or uses Undo
- **THEN** its prior state resumes at the current eligible site with the native gain transition
- **AND** the dry interval does not advance the private delay
