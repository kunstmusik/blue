## ADDED Requirements

### Requirement: Blue Share account lifetime and result isolation

Blue SHALL retire abandoned sign-in attempts without losing accepted writes or reconciliation data, and isolate private results by account identity and session.

#### Scenario: Abandoned login

- **WHEN** a sign-in outlives its originating dialog
- **THEN** its result cannot authenticate the next dialog

#### Scenario: Account replacement

- **WHEN** a different user or a new session begins
- **THEN** private state from the prior account cannot populate the new view

#### Scenario: Unconfirmed publication

- **WHEN** the account closes before the receipt is known
- **THEN** the operation is not retried automatically and the correct account can reconcile
