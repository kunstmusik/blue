## ADDED Requirements

### Requirement: Windows desktop and loopback verification

Windows verification SHALL run the headless desktop checks and require actual execution of both authenticated Rust loopback integration cases in the real-engine job.

#### Scenario: Skipped loopback check

- **WHEN** no tests match a filter or an expected case is ignored
- **THEN** the job fails even if the Cargo process exits successfully

#### Scenario: Desktop coverage

- **WHEN** the Windows job runs
- **THEN** it retains the smoke checks, checks both lint modes and records headless suite counts
