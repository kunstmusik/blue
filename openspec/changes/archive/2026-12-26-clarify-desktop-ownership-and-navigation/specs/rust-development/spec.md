## ADDED Requirements

### Requirement: Desktop ownership and build evidence

The desktop SHALL keep a single owner for the extracted panel path and document measured build and verification boundaries before splitting a crate.

#### Scenario: Panel lifecycle

- **WHEN** the panel is opened, floated, revealed or released
- **THEN** one instance owns subscriptions and receives events while live

#### Scenario: Dispatch

- **WHEN** a retained or nested object appears
- **THEN** the desktop chooses the correct behavior without changing authored content or the wire format
