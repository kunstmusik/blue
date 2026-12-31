## ADDED Requirements

### Requirement: Withdraw and restore a shared Orchestra assignment

The host SHALL retire or reactivate a matching shared assignment independently of its last confirmed instrument body and other admitted targets.

#### Scenario: Disable a sounding assignment

- **WHEN** an eligible owner withdrawal is confirmed
- **THEN** later attacks cannot claim the withdrawn owner while the previous note finishes and the other sources keep sounding

#### Scenario: Restore the original identity

- **WHEN** history restores the same owner and route
- **THEN** the reactivated target uses its last confirmed body for future notes without applying unpublished text

#### Scenario: Reject another owner

- **WHEN** a different assignment reuses the number or a stale request is received
- **THEN** the host refuses the transition without installing the unconfirmed source
