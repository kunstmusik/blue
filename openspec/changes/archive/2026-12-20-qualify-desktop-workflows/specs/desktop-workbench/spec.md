## ADDED Requirements

### Requirement: Desktop qualification boundaries

The desktop SHALL report platform support before attempting managed playback discovery and maintain a reproducible desktop qualification workflow.

#### Scenario: Unavailable transport

- **WHEN** a platform lacks the managed transport
- **THEN** the support diagnostic precedes discovery of any executable or dynamic library

#### Scenario: Qualification record

- **WHEN** desktop checks are recorded
- **THEN** build, headless, real null-engine and physical coverage remain distinct per platform
