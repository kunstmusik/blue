## ADDED Requirements

### Requirement: Balance a new Subchannel

The panned dynamic Mixer SHALL apply stereo Balance on an eligible new Subchannel after its Post chain and before its output gate and meter. Unpanned playback and ordinary CSD MUST remain unchanged.

#### Scenario: Independent stereo endpoints

- **WHEN** Balance moves from center to either endpoint
- **THEN** the retained side has unity gain and the opposite side reaches silence without crossing lanes
- **AND** the Subchannel's Pre and Post Sends are unchanged
