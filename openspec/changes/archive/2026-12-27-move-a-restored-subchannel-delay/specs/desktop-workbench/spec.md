## ADDED Requirements

### Requirement: Move an independently restored Subchannel delay

The shared Mixer SHALL keep the active restored delay and its queued samples on a confirmed move between the original Subchannel Pre and Master Post sites.

#### Scenario: Move after restoring

- **WHEN** the user moves the restored active delay to Master Post and undoes the move
- **THEN** the restored instance and queued audio remain intact on the held source and Master runs last

#### Scenario: Conflicting edit

- **WHEN** a proposal changes another unconfirmed dependency or tries to use the retired token
- **THEN** the confirmed audio remains unchanged and cannot be transferred to a replacement
