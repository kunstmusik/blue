## ADDED Requirements

### Requirement: Capacity recovery at the native Mixer rack boundary

The native Mixer SHALL preserve the confirmed audio, owners and audible revision when all available processing racks are occupied or draining. A reservation SHALL remain unavailable until the block completing its expiry finishes.

#### Scenario: All racks occupied

- **WHEN** fifteen racks are retained and one drains in a sixteen-rack native performance
- **THEN** an additional processor is refused for capacity before and during the expiry block without replacing an active or draining instance
- **AND** bypassed racks retain their reservation until explicitly retired

#### Scenario: Explicit retry after expiry

- **WHEN** the expiry block has completed and a fresh request is prepared
- **THEN** a free rack may accept a new token with clean audio state
- **AND** cancelling an unpublished preparation does not consume the rack or change the confirmed path
