## ADDED Requirements

### Requirement: Stage numeric Mixer controls atomically

The host SHALL validate a bounded batch of distinct numeric ports before preparing a Mixer revision. Every write MUST use the same preparation fence and be acknowledged before publication.

#### Scenario: Prepare multiple ports

- **WHEN** two eligible port values are supplied for the same revision
- **THEN** both are prepared before the single publication and the existing first-port encoding is preserved

#### Scenario: Reject malformed requests before dispatch

- **WHEN** the list exceeds the native bound, contains a duplicate port or supplies an invalid target or value
- **THEN** the host refuses the batch before sending a preparation request

#### Scenario: Reject a later value

- **WHEN** a preceding write was accepted and the next value is refused or superseded
- **THEN** the earlier pending values cannot be published as a partial revision
- **AND** an uncertain outcome retires the pass without blindly retrying any write
