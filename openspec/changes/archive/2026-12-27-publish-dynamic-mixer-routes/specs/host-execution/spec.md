## ADDED Requirements

### Requirement: Confirm dynamic route ownership at publication

A managed routing worker SHALL allocate physical routes against the confirmed pass and Ready bounds, preserving the current graph until authenticated acknowledgement.

#### Scenario: Superseded or refused topology

- **WHEN** a projection is stale, rejected or unresolved
- **THEN** no unconfirmed owner is treated as audible and uncertain delivery follows the existing fence
- **AND** controls addressed to an earlier owner cannot be silently redirected

#### Scenario: Capture parallel routes

- **WHEN** a running held source is redirected through an added return and receives a parallel Send
- **THEN** both channels reflect the expected direct and parallel contributions after the bounded transition without another performance
- **AND** removal and restoration update the sound under the same pass
