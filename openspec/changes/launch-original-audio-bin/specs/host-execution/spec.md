## ADDED Requirements

### Requirement: Reader ownership for a launched audio bin

The host SHALL require the project audio grant and confirmed shared reader support before publishing a one-shot bin.

#### Scenario: Reader lifetime

- **WHEN** a source changes before publication or Stop races preparation
- **THEN** the stale binding cannot start or leak and a later authorized launch prepares fresh bytes

#### Scenario: Confirmed launch

- **WHEN** a prepared one-shot begins
- **THEN** only its bound excerpt sounds and the reader is retired after its last engine use
