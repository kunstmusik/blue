## ADDED Requirements

### Requirement: Resolve multiple linked writers during shared playback

The shared Mixer SHALL distinguish supported Track sources by their compiled and authored owners, independent of strip position.

#### Scenario: Reopen two linked Track writers

- **WHEN** two eligible linked Track instruments have reversed Mixer strips after save and reopen
- **THEN** their compiled targets, controls and gates remain independent during shared playback
- **AND** Master follows both writers

#### Scenario: An owner changes

- **WHEN** a voice's link or instrument generation no longer matches the installed owner
- **THEN** requests that rely on the stale owner are refused without assigning its voice to another Track
