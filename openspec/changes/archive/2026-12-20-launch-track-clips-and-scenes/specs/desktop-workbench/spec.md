## ADDED Requirements

### Requirement: Clip and scene launch in the workbench

The Clips panel SHALL support clip and scene launch through project-scoped controls. Launch supported pitched clips or scenes, stop one Track or all Clips, and show pending and applied changes using the negotiated shared engine. Respect quantization, loop and one-shot behavior.

#### Scenario: Apply clip and scene launch

- **WHEN** a supported row is launched
- **THEN** occupied bins start at the agreed boundary, Stop releases its Track and blanks retain previous playback

#### Scenario: Reject stale clip and scene launch actions

- **WHEN** a request is cancelled, superseded or rejected
- **THEN** no speculative playing state survives and no second performer starts
