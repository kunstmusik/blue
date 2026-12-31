## ADDED Requirements

### Requirement: Direct Java automation regression comparisons

Portable verification MUST exercise the committed Java automation corpus directly from Rust, retain live TypeScript comparisons on native and WASM, and distinguish supported values from documented limits. Tests SHALL use the recorded raw binary64 values and distinguish Java score fragments from final document formatting.

#### Scenario: A quantized value differs in its last bit

- **WHEN** the evaluator result differs by one bit from a supported Java expectation
- **THEN** the regression check fails and identifies the case even if formatting the value would hide the change

#### Scenario: Decimal resolution with a negative zero

- **WHEN** a parameter loads a decimal resolution of `-0.0`
- **THEN** the numeric playback resolution is positive zero before and after reload and the saved decimal retains its scale as `0.0`

#### Scenario: Verify disk events and unsupported input

- **WHEN** checking Java disk automation cases
- **THEN** verification compares initialization and ordered score text with explicit final note spelling rules and checks unsupported input for the expected rejection separately
