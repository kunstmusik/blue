## ADDED Requirements

### Requirement: Validate new Subchannel observations

The managed engine adapter SHALL publish Subchannel peaks only for the active engine, current route slot and confirmed incarnation. Missing observations MUST NOT be synthesized from control values.

#### Scenario: Reuse a slot

- **WHEN** a Subchannel is removed and replaced in its previous slot
- **THEN** delayed values with the previous incarnation are discarded
- **AND** current source and Master observations continue independently
