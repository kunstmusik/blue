## ADDED Requirements

### Requirement: Preserve the separate historical channel scalar

Rust SHALL migrate the legacy mixer volume independently of channel level. Rust and the maintained TypeScript writer SHALL retain its non-unity value through saves, copies and edits. This metadata MUST NOT change gain or control assignments.

#### Scenario: Historical volume and level

- **WHEN** an old attribute-enabled mixer has a channel with explicit level and non-unity volume
- **THEN** retain both through two saves, edits and history while applying the same gain as the equivalent channel with no legacy scalar.

#### Scenario: Ambiguous scalar

- **WHEN** a scalar is malformed, competes with another representation or has no level
- **THEN** reject the input before replacing the open project.
