## ADDED Requirements

### Requirement: Retirement and rapid restoration of a stateful Mixer processor

A shared Mixer performance SHALL preserve the audio lifetime of each admitted stateful processor across retirement and restoration. Restoring a confirmed removal before its fade completes SHALL start a distinct instance without reactivating the retiring one.

#### Scenario: Restore while a previous delay still drains

- **WHEN** a 48 kHz performance adopts a fresh delay 64 to 448 frames after removing its predecessor
- **THEN** both instances process in native order for the overlap, each at most once per block, and the new delay emits no old queued samples
- **AND** the source continues, Master remains last and the measured stereo samples agree with independent predictions through expiry and the first new echoes

#### Scenario: Cancel before retirement

- **WHEN** the user undoes a prepared removal before it becomes audible
- **THEN** the original processor, held source and delay memory remain continuous without a new installation
