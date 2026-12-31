## ADDED Requirements

### Requirement: Reproducible Rust verification costs

Contributor guidance SHALL distinguish focused, component, full integration and release checks. Faster local feedback MUST preserve all applicable integration and packaging checks. Verification cost comparisons SHALL identify the workload, revision, environment, cache state, coverage and outcomes. Timing collection MUST remain opt-in.

#### Scenario: Iterate on a desktop change

- **WHEN** a contributor runs one filtered desktop test during development
- **THEN** the guidance explains how to confirm the intended test ran and which full checks apply before integration

#### Scenario: Evaluate a verification change

- **WHEN** maintainers compare local builds and existing CI runs
- **THEN** they can distinguish clean, unchanged and edited builds, storage use, elapsed time and summed runner time
- **AND** failed or missing observations remain visible and timing alone cannot establish equivalent coverage
