## ADDED Requirements

### Requirement: Processor order and attachment scopes

Blue SHALL verify processor semantics in Electron and portable Rust including chain order at Score, group, layer and placement scope.

#### Scenario: Ordered arithmetic

- **WHEN** two different scopes apply noncommuting operations
- **THEN** generated notes observe the Electron order

#### Scenario: Inactive chain

- **WHEN** a processor occurs only in an unused preset or muted placement
- **THEN** no host work is requested for it

#### Scenario: Missing dependency

- **WHEN** an active processor requires a missing scale or script runtime
- **THEN** generation fails explicitly without a partial result
