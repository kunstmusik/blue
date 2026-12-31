## ADDED Requirements

### Requirement: Shared transport and powered stop

Blue SHALL preserve the verified shared Score and Clips owner when stopping a supported powered performance.

#### Scenario: Powered stop

- **WHEN** Stop is requested in a supported powered run
- **THEN** the same graph parks and replay has fresh run authority

#### Scenario: Ownership

- **WHEN** a callback refers to a previous run
- **THEN** it cannot change the new transport
