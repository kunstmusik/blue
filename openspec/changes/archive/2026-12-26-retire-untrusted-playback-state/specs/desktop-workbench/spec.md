## ADDED Requirements

### Requirement: Retirement of untrusted live playback state

The desktop SHALL retire a live run with untrusted playback state and prevent its controls, observations and pending work from affecting subsequent playback.

#### Scenario: Failure during preview or dispatch

- **WHEN** the active run cannot trust its desired state, routing projection or observation
- **THEN** fail the pass, retire pending previews and outstanding writes, and leave the committed project intact.

#### Scenario: Restart after failure

- **WHEN** the user starts a new performance and a stale completion arrives
- **THEN** ignore the old completion and use only the new pass for playback and metering.
