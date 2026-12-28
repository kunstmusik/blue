## ADDED Requirements

### Requirement: Common physical placement for retained processors

At qualified fixed and movable routing sites the host SHALL use one physical row builder for ordered processor placements during startup and publication. It SHALL preserve each owner's admitted lifetime and validate exact rows before accepting a recovered outcome.

#### Scenario: Retained and restored processors

- **WHEN** a placement changes relative to a Send or a restored owner moves
- **THEN** the confirmed physical token appears once at the requested Pre or Post offset and the Send keeps its token

#### Scenario: Missing or stale owner

- **WHEN** a position is invalid or recovered rows identify another owner
- **THEN** the host declines the proposal or leaves its outcome unresolved without confirming a different graph
