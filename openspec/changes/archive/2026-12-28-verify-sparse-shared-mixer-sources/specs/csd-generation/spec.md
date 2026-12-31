## ADDED Requirements

### Requirement: Preserve sparse source ownership in the shared Mixer

The shared Mixer SHALL resolve supported sparse Orchestra assignments independently of strip position after save and reopen.

#### Scenario: Reopen three sources in reverse strip order

- **WHEN** a composer reopens a supported project with three nonconsecutive assignments playing into reversed strips
- **THEN** each source retains its own controls and Mixer path and Master runs last
- **AND** an individual control change leaves the other voices on their intended routes

#### Scenario: Reject an unsupported mapping

- **WHEN** the shared graph cannot establish unique owners or exceeds capacity
- **THEN** the routing companion refuses the graph before it can publish an incorrect mapping
