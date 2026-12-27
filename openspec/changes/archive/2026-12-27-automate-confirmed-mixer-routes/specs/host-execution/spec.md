## ADDED Requirements

### Requirement: Address automation on a confirmed dynamic route

The host SHALL limit dynamic Mixer automation to a currently confirmed endpoint on a supporting pass. It SHALL derive the binding from the acknowledged owner, reject stale or foreign controls and prevent ordinary writes from overriding an active curve.

#### Scenario: Install, adjust and release a curve

- **WHEN** a running Score installs, changes and releases an automation curve on an eligible new Mixer route
- **THEN** the owner follows its curve on the current play clock and resumes its stored manual value on release
- **AND** manual control remains unavailable until release is confirmed

#### Scenario: Decline a stale or unqualified owner

- **WHEN** the peer does not support the feature, a token has been reassigned, an owner belongs to another pass or a delivery is refused
- **THEN** no unrelated binding is changed and an outright refusal leaves the previous sounding control intact
- **AND** uncertainty cannot release the owner for competing use

#### Scenario: Restore refused after successful deletion

- **WHEN** the automation definition has been removed but restoring the stored manual value is refused
- **THEN** the host keeps the endpoint reserved, reports an incomplete release and can retry the restore without deleting twice
- **AND** a new explicit assignment can reinstall the definition
