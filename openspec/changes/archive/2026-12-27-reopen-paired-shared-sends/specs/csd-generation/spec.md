## ADDED Requirements

### Requirement: Reopen paired manual Pre and Post Sends for shared playback

Shared routing SHALL qualify the manual stereo pair only when each tap and its saved destination are unambiguous. Each Send SHALL keep its own authored amount, identity and enabled state.

#### Scenario: Reopen a pair

- **WHEN** a supported source has a manual Pre and Post Send to one or two empty Subchannels after XML reload
- **THEN** the shared routing companion preserves both tap contributions, their separate gates and the Mixer after all producers

#### Scenario: Edited second attachment

- **WHEN** a pending edit changes the second tap, target or enabled state while the earlier layout is being admitted
- **THEN** the layout comparison rejects the mismatch even if all channel identities match and either Send is inaudible
