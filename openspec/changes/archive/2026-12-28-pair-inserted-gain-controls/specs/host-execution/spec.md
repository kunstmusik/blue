## ADDED Requirements

### Requirement: Own the paired gain and mode of an automated Score insertion

The host SHALL stage the private gain and its mode together for a qualified automated ordinary Score insertion, verify both reservations before later edits, and retain exclusive control until the installation is definitively refused or removal is confirmed.

#### Scenario: Admit and update an automated pair

- **WHEN** the host installs the processor on a running ordinary Score
- **THEN** it first creates both definitions together with automatic mode enabled
- **AND** a curve edit preserves the same mode, clock, owner and logical port identities

#### Scenario: Retire or lose a pair

- **WHEN** installation is definitively refused or a confirmed processor is removed
- **THEN** the host withdraws both definitions before permitting reuse
- **AND** missing reservations, partial withdrawal or uncertain delivery prevent further writes on that session
