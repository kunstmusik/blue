## ADDED Requirements

### Requirement: Musical tempo positions

The portable project codec SHALL retain BBT, BBST and BBF tempo positions with their authored fields and resolve them against the declared meter before validating the tempo sequence.

#### Scenario: Save and reopen a musical ramp

- **WHEN** a project mixes beat positions with bar-relative tempo changes
- **THEN** canonical save and reload retain each position, BPM and curve and reproduce the same resolved timing with the map enabled or disabled

#### Scenario: Reject conflicting positions

- **WHEN** a position conflicts with a legacy beat, exceeds the active meter, duplicates or precedes its predecessor, or requires an unsupported elapsed-time clock
- **THEN** loading fails at the offending input without replacing the active document
