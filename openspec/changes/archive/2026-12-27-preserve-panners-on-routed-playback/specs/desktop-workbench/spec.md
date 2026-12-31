## ADDED Requirements

### Requirement: Operate compiled panners on a routed Score

The desktop SHALL retain existing control and history behavior for compiled stereo panners when it chooses a dynamic Score companion.

#### Scenario: Author a Subchannel during a performance

- **WHEN** a composer operates an existing panner, edits a route and undoes or redoes a panner change
- **THEN** the held signal follows supported operations without restarting playback
- **AND** unsupported shapes and changes of the global enable setting retain an honest replay indication
