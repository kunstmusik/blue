## ADDED Requirements

### Requirement: Preservation of unmatched arrangement and mixer channels

Blue SHALL retain authored Mixer channels and their effects when the Arrangement lacks a counterpart, and SHALL NOT infer destructive repair from project activation.

#### Scenario: Unmatched strip

- **WHEN** a project contains a channel with no corresponding assignment
- **THEN** save and canonical reload preserve its name, effects, parameters and output route

#### Scenario: Unmatched instrument

- **WHEN** an assignment using Mixer output has no corresponding strip
- **THEN** the generation result is checked against the reference and no unrelated channel is renamed or removed
