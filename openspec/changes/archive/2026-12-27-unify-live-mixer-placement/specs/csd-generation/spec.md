## ADDED Requirements

### Requirement: One ordered placement model for startup and added processors

Qualified effects already present when audio starts and qualified live additions SHALL use the same ordered placement and acknowledgment rules. Surviving owners preserve their storage on a change of position. Removal and recreation allocate a fresh lifetime.

#### Scenario: Edit an occupied graph

- **WHEN** a second compatible processor is copied or inserted beside a startup processor and a Send, moved across the Send, bypassed, removed and restored
- **THEN** the Mixer runs the acknowledged order exactly once and retains only the surviving owners and controls, with distinct memory for a restored or copied owner

#### Scenario: Reject unsafe alternatives

- **WHEN** a replacement conflicts with an existing writer, is superseded or cannot be prepared
- **THEN** the last confirmed audio and automation remain authoritative and explicit recovery can proceed without resurrecting the refused edit

#### Scenario: Silence a manual Send after a refused insert

- **WHEN** a supported ordinary Score cannot apply a processor change and the user turns off one manual Send
- **THEN** only that Send may close on its confirmed graph and processor ownership stays unchanged
- **AND** a superseded owner, active writer, mismatched graph or switch of another Send cannot authorize the change

#### Scenario: Preserve existing controls during playback

- **WHEN** playback admits an occupied chain with a saved manual Send or the user temporarily removes a soloed source
- **THEN** the first drag and cancellation address the admitted Send immediately, and only surviving or restored source identities contribute their Solo switches
