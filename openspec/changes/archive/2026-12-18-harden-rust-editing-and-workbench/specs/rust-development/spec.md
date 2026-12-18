## ADDED Requirements

### Requirement: Rust implementation review

The project MUST provide review guidance for native errors and history boundaries, ordinary module resolution, semantic styling, render ownership, background publication, gesture cancellation and foreign callbacks. Changes SHALL identify sensitive boundaries and verify their failure paths.

#### Scenario: A new editor

- **WHEN** contributors implement a durable gesture in GPUI
- **THEN** the scoped guidance identifies the command, cancellation, scale, render and review checks they need to cover
