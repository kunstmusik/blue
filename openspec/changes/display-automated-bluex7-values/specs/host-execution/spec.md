## ADDED Requirements

### Requirement: Observe exported parameter values without blocking playback control

The engine worker SHALL provide bounded read-only observations of confirmed exported channels for the active pass without interfering with commands or Stop.

#### Scenario: Confirmed live value

- **WHEN** the pass is confirmed and an exported automated channel differs from its staged value
- **THEN** the observation reports the live value tied to that pass and binding

#### Scenario: Unavailable or unconfirmed sample

- **WHEN** the transport lacks observation support, export is unconfirmed or the read fails or times out
- **THEN** the observation is unavailable, a staged value cannot be published as live and subsequent commands and Stop remain usable

#### Scenario: Delayed response

- **WHEN** a cancelled observation completes after the pass changes
- **THEN** its response cannot satisfy a later command or appear in the current observation
