## ADDED Requirements

### Requirement: Use the instrument association for a shared Mixer source

For a supported shared Mixer layout the routing companion SHALL accept an unambiguous explicit source association independently of the channel display name and SHALL retain the legacy match for an unassociated source.

#### Scenario: Custom display name

- **WHEN** a manually routed numeric instrument is linked to a source with a different display name
- **THEN** save and reopen preserve the link, the Mixer remains after the source and the shared companion retains its control and routing identities

#### Scenario: Conflicting display name

- **WHEN** a source name resembles the assignment but an explicit association selects a different owner
- **THEN** the shared companion refuses that evidence without changing the persisted project
