## ADDED Requirements

### Requirement: Restart local OSC without losing a running listener

Blue SHALL allow explicit restart of the active loopback OSC listener from Settings and keep the old service on replacement failure.

#### Scenario: Bind failure

- **WHEN** the new listener cannot bind
- **THEN** the original continues listening and the user sees a diagnostic

#### Scenario: Restart

- **WHEN** a listener is restarted successfully
- **THEN** old queued input cannot affect later playback
