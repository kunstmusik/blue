## ADDED Requirements

### Requirement: Live meter recovery and audio correspondence

The desktop SHALL preserve the most recent accepted meter sequence within a playback pass across invalid readings. It SHALL discard the faulty readings and accumulated peaks independently of audio transport. A shared Scheduled Score's active Master meters SHALL reflect the signal delivered to each corresponding output through live fader edits and their reversal.

#### Scenario: Fault followed by delayed readings

- **WHEN** a shared observation supplies a wrong lane count after a valid window and then delayed windows at or below the last accepted sequence
- **THEN** the readings remain unavailable without stopping playback or retaining old peaks
- **AND** a later valid sequence restores metering even if a defect was reported in the same observation

#### Scenario: Recovery before the display polls

- **WHEN** a clip was displayed and a defect followed by a quieter valid reading occurs before the next display poll
- **THEN** the recovered reading immediately replaces the previous RMS, numeric maximum, peak hold and clip latch
- **AND** subsequent readings retain fresh holds and respect any explicit strip clear through the recovered sequence

#### Scenario: Held note through a level edit and undo

- **WHEN** a metered shared Scheduled Score holds a stereo note while its source fader is lowered and the change undone
- **THEN** the same pass continues sounding and both source peak levels follow the gain
- **AND** the settled Master peak and RMS of each lane agree with that output's captured audio before, during and after the edit

#### Scenario: Retired pass after Stop

- **WHEN** a Score stops and is replayed
- **THEN** the retired pass's readings and peak-clear requests cannot affect the replay, which has an independent sequence
