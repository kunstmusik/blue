## ADDED Requirements

### Requirement: Guard observed Clip changes through native consumption

For desktop scoped Clip changes the host SHALL reject a changed run, unconsumed predecessor, changed affected source or pending ownership, or new affected activation since the latest worker poll. When an affected reservation can cross before consumption, the engine SHALL check its pending command identity on that Track before any mutation.

#### Scenario: A reused Clip instance between polls

- **WHEN** the host reads a fresh effect on a requested Track with the same instance as the worker observed
- **THEN** no scoped Stop, Return or scene based on that observation is sent

#### Scenario: A pending launch crosses during verification

- **WHEN** an affected launch takes effect after the host observation but before native consumption
- **THEN** the engine reports a stale source and no member of the delayed action changes voices or pending ownership

#### Scenario: Negotiating pending ownership

- **WHEN** the engine lacks the pending ownership capability
- **THEN** requests requiring it are refused without fallback and unaffected requests retain the original encoding

#### Scenario: Obsolete or foreign observation

- **WHEN** a caller submits an observation after another poll, a graph publication or a Clip command, or submits an observation from a different session
- **THEN** the host refuses it even when the run, Track, source and pending fields are identical
