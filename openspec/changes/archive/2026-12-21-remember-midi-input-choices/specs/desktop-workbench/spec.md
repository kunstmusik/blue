## ADDED Requirements

### Requirement: Remember MIDI device choices

Blue SHALL persist MIDI input choices separately from the active connection and require explicit discovery and reconnection.

#### Scenario: Disabled input

- **WHEN** a user commits a disabled input
- **THEN** the active source releases any held notes and cannot reopen until enabled

#### Scenario: Reconnect

- **WHEN** a saved input reappears
- **THEN** the app requires a fresh connection decision
