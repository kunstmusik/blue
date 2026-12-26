## ADDED Requirements

### Requirement: Clip refresh failure recovery

The desktop SHALL retire a Clip pass whose refresh worker or coordination state has failed. It MUST NOT use untrusted fingerprints or publish stale queued work.

#### Scenario: Refresh preparation fails

- **WHEN** the worker unwinds or synchronization fails
- **THEN** wake both participants, reject queued and retried updates and end the affected pass with a failure distinct from ordinary Stop.

#### Scenario: Acknowledgement during Undo

- **WHEN** the engine accepts an update while a newer revision is requested
- **THEN** record the accepted baseline before exposing the change, or retire the pass on failure. A new Play uses an independent channel.
