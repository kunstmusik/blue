## ADDED Requirements

### Requirement: Expose confirmed dynamic Mixer targets

The projection SHALL associate each dynamic return fader and eligible Send amount with its correct authored owner and parameter and its resolved physical incarnation.

#### Scenario: Reorder and restore

- **WHEN** surviving Sends change order or a removed return is restored
- **THEN** targets are mapped from the resolved identities, never from row numbers or names
- **AND** compiled channel controls and automated parameters are not exposed as fresh dynamic faders
