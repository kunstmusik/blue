## ADDED Requirements

### Requirement: Adopt dynamic processor placement atomically

The route worker SHALL bind each supported processor at most once to the confirmed graph. It MUST distinguish a placement-only change from an identical graph and refuse to authorize stale placements.

#### Scenario: Retain a ringing processor

- **WHEN** the same private processor is moved through a Send or onto another strip and back
- **THEN** captured audio demonstrates the expected transfer and feedback state
- **AND** a rejected proposal or later gate update cannot install an unconfirmed transfer
