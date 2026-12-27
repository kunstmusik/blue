## ADDED Requirements

### Requirement: Move a retained Subchannel delay during shared playback

The Mixer SHALL preserve the retained saved delay and its history when the enabled processor moves between its original Subchannel Pre and Master Post within an admitted shared session.

#### Scenario: Move and restore

- **WHEN** a composer moves the original delay to Master Post and then undoes the move
- **THEN** there is one processor, the delay state survives both boundaries, and the held source and saved Send keep their identities

#### Scenario: Refuse a different owner

- **WHEN** a requested move uses another effect or an unsupported combination
- **THEN** the previously confirmed mix remains recoverable without granting its owner to a different entry
