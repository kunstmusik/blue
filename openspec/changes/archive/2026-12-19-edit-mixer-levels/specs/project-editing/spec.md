## ADDED Requirements

### Requirement: Reversible mixer levels

Native and WASM edits SHALL accept finite manual strip levels from −96 to +12 dB inclusive and preserve unrelated parameters, stored automation and mute state.

#### Scenario: Precise change

- **WHEN** a user sets a single manual channel to −12 dB and saves, undoes and redoes
- **THEN** only its gain changes, its parameter ID survives and the reloaded render reproduces the saved gain. A −96 dB setting remains distinct from mute

#### Scenario: Ineligible change

- **WHEN** a request is out of range, malformed, stale or targets an automated level
- **THEN** the command is rejected without changing any value, automation, history position or prepared playback
