## ADDED Requirements

### Requirement: Identify an authorized-host-only Mixer sample request

The portable Mixer SHALL keep the closed Master Pre sample operation distinct from live definitions which require no file access.

#### Scenario: Request a sample using the static effect program

- **WHEN** an eligible sample effect is added to an initially empty live rack
- **THEN** the request identifies the authored reference, processor, selector incarnation and clock
- **AND** the ordinary live definition path cannot turn the reference into executable Csound or authorize a read

#### Scenario: Change an owner or program

- **WHEN** the selector is recreated or the requested program no longer meets the qualified layout
- **THEN** the edited proposal cannot inherit a prior reader by matching a filename or serialized widget ID
