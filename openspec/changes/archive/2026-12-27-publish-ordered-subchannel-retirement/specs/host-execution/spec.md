## ADDED Requirements

### Requirement: Atomic retirement of ordered Score Subchannel processors

The native host SHALL publish a qualified saved Subchannel removal and its ordered processor changes as one acknowledged Score revision, preserving surviving processor lifetimes and Master-last execution.

#### Scenario: Retire a bypassed startup gain and an enabled live delay

- **WHEN** the saved Subchannel receives two manual Post Sends and both Pre processors are removed with the strip after prior revisions settle
- **THEN** both Sends switch to Master in the same adoption as removal of the strip and its gain and delay
- **AND** the continuing stereo output reflects the direct and redirected signal after the transition with no further contribution from the deleted delay

#### Scenario: Restore bypass before enabling

- **WHEN** Undo restores the strip after settlement and a later revision enables its restored gain
- **THEN** both Sends reach a fresh strip with a bypassed gain ahead of a fresh delay, and enabling the gain preserves that delay’s memory
- **AND** unrelated sounding owners remain continuous and old strip observations and control writes have no authority

#### Scenario: Reject or retire safely

- **WHEN** the proposed change lacks an exact witness, overlaps an unsafe fade, exceeds available capacity or lacks a trustworthy acknowledgement
- **THEN** no partial routing or processor image is accepted and no unavailable position is reused
- **AND** a known rejection preserves the confirmed pass while an unresolvable outcome retires the untrusted pass without replaying the edit
