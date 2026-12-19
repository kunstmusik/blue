## ADDED Requirements

### Requirement: Project meter preferences

The project SHALL preserve and reversibly edit meter enablement and the selected supported profile on native Rust and WASM without serializing measured values.

#### Scenario: Reopen a selection

- **WHEN** a composer changes profile, disables metering, saves, then undoes and redoes
- **THEN** enablement and the original profile are independently restorable. Reload selects the saved settings and other mixer data remains intact

#### Scenario: Invalid preference

- **WHEN** a caller proposes an unsupported profile or uses an obsolete document revision
- **THEN** the complete edit is rejected and the previous settings and history remain intact
