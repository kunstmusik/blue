## ADDED Requirements

### Requirement: Adopt sparse shared voices independently

The host SHALL maintain independent confirmed source state for each admitted numeric shared target, preserving the existing launcher and Mixer revision guards.

#### Scenario: Independent changes

- **WHEN** one target is replaced and a different target is selected
- **THEN** the later attack on each target follows its own last confirmed body and releases already in progress continue

#### Scenario: Reject or roll back one target

- **WHEN** a candidate fails or the native engine reports a prior initialization failure
- **THEN** only the affected voice is reconciled and an uncorrelated reply cannot become a successful edit
