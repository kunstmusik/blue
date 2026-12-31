## ADDED Requirements

### Requirement: Recover a live Subchannel in Balance mode

For an otherwise supported Subchannel added during playback, the live projection SHALL accept Balance when the active mode returns to Balance even when inactive Stereo Pan width or Dual Pan positions differ from their defaults. Inactive coordinates SHALL remain in the document and SHALL NOT be delivered as independent controls on the one-coordinate writer.

#### Scenario: Restore Balance after a deferred edit

- **WHEN** a composer chooses an unsupported pan mode on a new Subchannel, changes its settings and selects Balance again
- **THEN** the running mix retains its previously confirmed route through the refusal
- **AND** returning to Balance publishes the supported position and enables subsequent eligible controls on the same owner

#### Scenario: Undo and Redo

- **WHEN** history revisits both modes or the document is reopened
- **THEN** authored positions and width remain intact, and revisiting an unsupported mode does not partially install it
