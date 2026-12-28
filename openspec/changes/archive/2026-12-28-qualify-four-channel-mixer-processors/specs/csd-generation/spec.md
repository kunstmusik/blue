## ADDED Requirements

### Requirement: Match the running width for Master Post insertion

The ordinary four-output routing companion SHALL process all four lanes in order for eligible independent Master Post gains.

#### Scenario: Install and reverse matching gain

- **WHEN** a matching four-input four-output gain is installed and undone on an eligible pass
- **THEN** the same pass processes every lane with its own gain and restores each original signal

#### Scenario: Decline incompatible declarations

- **WHEN** either processor width differs from the running width or the program cannot assign all outputs safely
- **THEN** the previous confirmed graph keeps playing and the refusal explains the required correction
