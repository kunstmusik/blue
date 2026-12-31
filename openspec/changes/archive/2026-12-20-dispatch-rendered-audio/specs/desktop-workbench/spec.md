## ADDED Requirements

### Requirement: Render completion actions

Blue SHALL offer Render to Disk and Play and Render to Disk and Open beside Render to Disk.

#### Scenario: Completion

- **WHEN** the selected destination is published
- **THEN** the requested action uses that completed file once

#### Scenario: Cancellation

- **WHEN** publication fails or is cancelled
- **THEN** no playback or reveal occurs
