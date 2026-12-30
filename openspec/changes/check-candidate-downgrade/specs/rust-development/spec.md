## ADDED Requirements

### Requirement: Candidate upgrade and recovery evidence

Candidate qualification SHALL separate exercised upgrade and rollback paths from simulations and from untested system or account changes.

#### Scenario: Reopen a preserved project

- **WHEN** an older package is reopened after a candidate save in a disposable profile
- **THEN** check the expected settings, referenced media and project state and record which recovery path was exercised

#### Scenario: Rollback needs further access

- **WHEN** a system installation or separate account cannot be exercised safely
- **THEN** preserve that platform gap explicitly without using a real profile
