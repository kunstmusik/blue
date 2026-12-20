## ADDED Requirements

### Requirement: Script instrument authoring

The portable project SHALL support Python and JavaScript assignment creation, source editing and standalone transfer without running the source.

#### Scenario: Revise a script

- **WHEN** an instrument is edited, undone and redone
- **THEN** the stable assignment and its local code survive canonical reload

#### Scenario: Reject invalid input

- **WHEN** an incompatible resource is imported
- **THEN** the existing instrument and history are unchanged
