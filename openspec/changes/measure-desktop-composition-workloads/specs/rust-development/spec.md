## ADDED Requirements

### Requirement: Matched desktop composition measurements

Blue SHALL measure equivalent desktop operations separately from portable model work.

#### Scenario: Comparison

- **WHEN** startup or interaction samples are compared
- **THEN** inputs, boundaries, environment and process coverage are reproducible

#### Scenario: Failed operation

- **WHEN** a workload ends in the wrong state
- **THEN** its failure remains visible outside successful latency samples
