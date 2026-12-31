## ADDED Requirements

### Requirement: Authenticate fresh Balance separately

The control worker SHALL distinguish Balance from gain on the same Subchannel and accept only a current eligible binding and a finite normalized value.

#### Scenario: Stale balance

- **WHEN** a removed Subchannel is restored or another owner uses its slot
- **THEN** its previous Balance binding cannot write and its fader binding cannot address Balance
