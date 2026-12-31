## ADDED Requirements

### Requirement: Multi-value BlueSynthBuilder replacements

Generation MUST resolve the individual slider and axis names and their linked parameters using the live TypeScript contract.

#### Scenario: Expand multiple values

- **WHEN** an instrument refers to multiple bank entries and both XY axes
- **THEN** the resulting CSD uses the corresponding values or parameter bindings on native Rust and WASM
