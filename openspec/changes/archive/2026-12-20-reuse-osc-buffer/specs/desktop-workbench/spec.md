## ADDED Requirements

### Requirement: OSC datagram storage lifetime

Blue SHALL reuse one receive buffer per OSC listener and decode only bytes received.

#### Scenario: Packet boundary

- **WHEN** a short datagram follows a longer one
- **THEN** only the new packet contributes to dispatch and malformed input is ignored

#### Scenario: Restart

- **WHEN** the listener stops and rebinds
- **THEN** no old packet reaches the replacement binding
