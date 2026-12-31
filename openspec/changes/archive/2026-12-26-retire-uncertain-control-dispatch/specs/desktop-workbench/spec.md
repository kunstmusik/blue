## ADDED Requirements

### Requirement: Control dispatch integrity

The desktop SHALL treat failed access to shared permission or dispatch state as loss of authority. It MUST NOT interpret uncertainty as authorization or proof of non-delivery.

#### Scenario: Failed reply coordination

- **WHEN** a pending reply can no longer establish permission after a worker failure
- **THEN** retire it once without launching new work, publishing a file or applying an edit.

#### Scenario: Uncertain launch

- **WHEN** a command may have reached the engine
- **THEN** do not repeat the request or start a fallback without a correlated, definitive outcome, and ignore stale acknowledgements from other runs.
