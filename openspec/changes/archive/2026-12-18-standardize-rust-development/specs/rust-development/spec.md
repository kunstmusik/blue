## ADDED Requirements

### Requirement: Reproducible development handoff

Contributors SHALL be able to locate current Rust ownership, planned capabilities, validation commands, review responsibilities and licensing requirements from the checkout alone. A change with tasks MUST identify executable checks, license review, review of the integrated result and durable evidence. Visible ports MUST identify the Electron implementation and matched capture checks.

#### Scenario: A new desktop change

- **WHEN** a visible port lacks its reference, verification command or comparison task
- **THEN** the delivery check identifies the missing information before archival

#### Scenario: Unfinished acceptance

- **WHEN** a change still has incomplete acceptance work
- **THEN** the change can remain active but cannot pass the archive checks

### Requirement: Rust dependency and notice verification

Both locked Cargo graphs MUST have independently reproducible inventories. Verification SHALL flag changes and unidentified licenses for review. Desktop notice verification MUST check staged content against the maintained sources.

#### Scenario: Changed dependency

- **WHEN** a package, version, source or declared license changes in one graph
- **THEN** verification identifies the difference and leaves the checked-in inventory unchanged

#### Scenario: Damaged notice

- **WHEN** a required notice in the staged desktop bundle is missing or changed
- **THEN** verification fails and identifies that notice
