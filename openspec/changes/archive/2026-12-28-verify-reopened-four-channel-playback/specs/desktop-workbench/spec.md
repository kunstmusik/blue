## ADDED Requirements

### Requirement: Edit saved four-channel Master Post gains during playback

The desktop SHALL deliver eligible Master Post gains on the first pass after reopening a compatible ordinary four-channel project.

#### Scenario: Reopen, bypass and extend a saved rack

- **WHEN** a composer starts an eligible saved rack, bypasses one processor, undoes, inserts another compatible gain and undoes again
- **THEN** all four signals follow the committed values on the same pass
- **AND** the two original processors retain their identities and independent settings
