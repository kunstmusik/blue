## ADDED Requirements

### Requirement: Qualified terminal return removal

A running routing projection SHALL distinguish an eligible removal of the only stateless return from a general absent strip. It MUST preserve every compiled Send token and avoid adopting speculative changes.

#### Scenario: Redirect distinct incoming paths

- **WHEN** the only return has no processors, Sends, external inputs or protected gates and the committed mix removes it from a compatible graph
- **THEN** the incoming outputs and Sends reach Master together with their original contributions
- **AND** Undo can restore the same return while a different owner with its old name cannot claim that slot

#### Scenario: Previous edit rejected

- **WHEN** the preceding routing base differs from the confirmed graph or the projected edit could bypass a protected path
- **THEN** the candidate cannot open the fallback
- **AND** a later unrelated edit cannot retry that rejected opening
