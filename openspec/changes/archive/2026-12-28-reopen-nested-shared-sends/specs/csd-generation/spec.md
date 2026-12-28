## ADDED Requirements

### Requirement: Preserve nested manual Sends in shared playback

The shared Mixer SHALL preserve valid manual Sends from Subchannels to downstream Subchannels inside supported limits and process Master last.

#### Scenario: Reopen a saved Subchannel Send

- **WHEN** a supported Subchannel feeds another Subchannel through a saved Pre or Post Send
- **THEN** the receiving strip includes each contribution once in dependency order
- **AND** the Send retains its own control binding and observes its tap position

#### Scenario: Reject an unsafe route

- **WHEN** a nested route would create feedback even through a disabled or zero-level Send or the destination cannot be resolved uniquely
- **THEN** the shared Mixer refuses the layout without changing the confirmed graph
