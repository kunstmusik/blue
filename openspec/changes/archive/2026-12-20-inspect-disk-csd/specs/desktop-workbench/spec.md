## ADDED Requirements

### Requirement: Profile-specific CSD inspection

Blue SHALL display the requested disk or realtime CSD in a read-only dialog from the current project.

#### Scenario: Distinct profiles

- **WHEN** the project has distinct sample rates
- **THEN** each action shows its own generated text without starting playback or writing a file

#### Scenario: Dismiss

- **WHEN** the user closes the dialog during compilation
- **THEN** work is cancelled and cannot reopen the dialog
