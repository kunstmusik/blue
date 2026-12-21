## ADDED Requirements

### Requirement: Zak audition isolation

Blue SHALL preserve selected Zak lines and audible readers in an isolated audition snapshot.

#### Scenario: Audition

- **WHEN** the user auditions a Zak line and a sound driven by that channel
- **THEN** the captured signal follows the selected control and unrelated placements stay silent
