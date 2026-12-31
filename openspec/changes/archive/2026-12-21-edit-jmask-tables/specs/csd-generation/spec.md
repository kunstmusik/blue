## ADDED Requirements

### Requirement: Controlled JMask random and Heap order comparisons

Blue SHALL compare JMask shared random consumption and controlled Heap order against live Electron generation.

#### Scenario: Controlled draw sequences survive reload

- **WHEN** a seeded multi-generator JMask or a JMask Heap with controlled shuffle draws is generated before and after canonical reload
- **THEN** native Rust, Node WASM and Chromium WASM match the reference for the controlled score
