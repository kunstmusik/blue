## ADDED Requirements

### Requirement: Embedded Orchestra opcode workspace

Orchestra SHALL reuse the UDO editor for GenericInstrument and BlueSynthBuilder assignments while keeping pending changes bound to the original owner.

#### Scenario: Switch away from an unfinished UDO

- **WHEN** a composer selects a different assignment with a draft pending
- **THEN** the draft either commits on the original owner or remains recoverable without applying to the destination
