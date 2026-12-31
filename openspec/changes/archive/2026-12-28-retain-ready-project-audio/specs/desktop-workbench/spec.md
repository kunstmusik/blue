## ADDED Requirements

### Requirement: Retain active managed playback

The desktop SHALL apply Always On to an already playing or paused shared Score or Clips run with confirmed managed input before its next Stop.

#### Scenario: Select Always On during a shared run

- **WHEN** the saved preference changes to Always On during confirmed shared playback and the user stops
- **THEN** park the same run, retain managed input and allow replay
- **AND** switching back releases the preference hold at safe idle without replacing explicit Power ownership

#### Scenario: Exclude unconfirmed playback

- **WHEN** a run is preparing, lacks managed input, has fallen back to ordinary playback or has been replaced
- **THEN** changing the preference alone does not start, capture or restart it

#### Scenario: Stop an independent stock Score

- **WHEN** the composer stops an independent stock Score or the pass completes with Always On selected
- **THEN** retire the single-use stock performer without implicitly initializing another project orchestra
- **AND** allow the composer to request a new performance directly through Play, preserving independent live editing where available
