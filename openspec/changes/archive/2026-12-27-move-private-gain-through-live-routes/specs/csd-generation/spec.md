## ADDED Requirements

### Requirement: Recognize the installed private gain on any qualified tap

A running Mixer accepting new inserts SHALL recognize one isolated private stereo gain using its existing strict opcode shape. It SHALL retain the opcode identity on moves and refuse unrelated bindings, replacement identities or dependencies.

#### Scenario: Edit an inserted private gain

- **WHEN** the existing private opcode changes only its supported scalar at the confirmed position
- **THEN** the same owner's two gain lanes reflect the new value without compiling arbitrary opcode text
- **AND** a move or Undo preserves the effect and opcode identity

## MODIFIED Requirements

### Requirement: Private gain UDO qualification

The portable live Mixer MUST recognize a single isolated Master Post gain defined by a classic mono audio UDO applied separately to both stereo lanes. The replacement MUST contain only generated operations with validated numeric coefficients.

#### Scenario: Change the private coefficient

- **WHEN** the local attenuation changes while the definition remains eligible
- **THEN** the same processor key projects the new stereo gain and ordinary compilation keeps the authored UDO

#### Scenario: Reject a dependency or an unsupported operation

- **WHEN** the UDO has an external caller, an ambiguous owner, a changed control binding or unsupported code
- **THEN** no private gain replacement is admitted

#### Scenario: Reject a substituted startup definition

- **WHEN** the stock or companion CSD for an enabled private gain changes even without a length change
- **THEN** fixed and routed startup reject the mismatched source and preserve ordinary reduced startup for unrelated closed effects

#### Scenario: Require the original private gain owner

- **WHEN** a gain is pasted after startup, replaces a removed owner, or uses a new opcode identity or different signature
- **THEN** the fixed and startup-bound routed paths decline replacement until a new playback compilation qualifies it, even if a conflicting definition has since disappeared
- **AND** restoring the original qualified identities through Undo restores eligibility

#### Scenario: Install after confirmed retirement

- **WHEN** playback starts with an empty Mixer on the profile that accepts newly installed effects and the confirmed insert list is empty
- **THEN** a new or independently pasted private gain may qualify, including after confirmed removal of an earlier owner
- **AND** a single proposal that substitutes the current private owner or its opcode identity is refused

#### Scenario: Change an unsupported body again

- **WHEN** the composer confirms a second different unsupported UDO body with the same call sites
- **THEN** each edit reports that it waits for Play and the audible gain stays unchanged
- **AND** a subsequent supported body can be adopted by the same pass
