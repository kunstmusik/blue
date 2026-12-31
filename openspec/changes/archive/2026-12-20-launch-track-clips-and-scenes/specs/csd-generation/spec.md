## ADDED Requirements

### Requirement: Clip and scene launch contract

The project SHALL support clip and scene launch with validated project identities. Compile a fixed synth graph from committed data. Keep the one engine owner in Player. Validate revision, run, Track and instance receipts. Keep work off the UI thread. Block unsupported material with a diagnostic and keep existing Score playback available.

#### Scenario: Apply clip and scene launch

- **WHEN** a supported row is launched
- **THEN** occupied bins start at the agreed boundary, Stop releases its Track and blanks retain previous playback

#### Scenario: Reject stale clip and scene launch actions

- **WHEN** a request is cancelled, superseded or rejected
- **THEN** no speculative playing state survives and no second performer starts
