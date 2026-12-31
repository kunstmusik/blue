## ADDED Requirements

### Requirement: Replace a confirmed inserted gain curve on the Score clock

The host SHALL accept a curve-only replacement for the same acknowledged inserted Score gain, parameter and pass through its existing private channel. It SHALL preserve placement and the processor instance and SHALL NOT grant manual authority or treat a generic routing update as a curve acknowledgement.

#### Scenario: Replace the sounding curve

- **WHEN** the qualified curve changes at a later project revision and its acknowledged preimage still matches
- **THEN** the host updates the existing private definition without recompiling or changing the graph
- **AND** the replacement follows elapsed Score time without retriggering the voice

#### Scenario: A stale or refused update cannot change an owner

- **WHEN** the owner or playback epoch is stale or the engine definitively rejects the new curve
- **THEN** the previous confirmed curve remains authoritative
- **AND** ambiguous delivery or lost ownership stops further writes on the uncertain session
