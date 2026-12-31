## ADDED Requirements

### Requirement: Apply a detached Track body to Project Audio

The focused Track body shortcut and Apply to Audio control SHALL settle pending text once through history and submit only a matching committed body.

#### Scenario: Pending composition

- **WHEN** the user applies during IME composition
- **THEN** submission waits for successful settlement and a conflict leaves the draft recoverable

#### Scenario: Old editor

- **WHEN** a Track is replaced or its frame closes before completion
- **THEN** a delayed reply cannot update another editor or trigger another submission
