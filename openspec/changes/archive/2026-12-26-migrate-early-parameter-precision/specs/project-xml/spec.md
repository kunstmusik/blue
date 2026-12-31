## ADDED Requirements

### Requirement: Recover early mixer parameter forms

The portable mixer reader SHALL recover historical Volume and Send Amount parameters when their owner, units and precision semantics are established. It MUST reject ambiguous representations and any conversion that changes effective behavior.

#### Scenario: Historical manual controls

- **WHEN** a legacy mixer channel or Send contains a supported unquantized parameter with its level and dormant points
- **THEN** keep the manual level, enablement, point order, bounds, and curve through the current canonical format and reloading in both applications.

#### Scenario: Single active override

- **WHEN** one point at zero overrides a different manual level
- **THEN** preserve the manual level separately, use the fixed override in Blue Live, and keep the original history intact when copying a disabled Send.

#### Scenario: Unsafe conversion

- **WHEN** metadata, ownership or precision cannot be recovered losslessly
- **THEN** report the original member and leave the active project, revision and history unchanged.
