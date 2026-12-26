## ADDED Requirements

### Requirement: Player and worker retirement counts

Blue SHALL account for retired work without relying on elapsed time.

#### Scenario: Late completion

- **WHEN** an obsolete run completes after replacement
- **THEN** the new owner is unchanged and every retired resource is accounted for

#### Scenario: Interrupted write

- **WHEN** a host window is lost with an uncertain write
- **THEN** shutdown preserves reconciliation and does not resubmit the operation
