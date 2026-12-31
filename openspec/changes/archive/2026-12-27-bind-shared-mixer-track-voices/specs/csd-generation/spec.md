## ADDED Requirements

### Requirement: Bind a Track instrument to its shared Mixer strip

The optional shared routing companion SHALL bind one eligible Track instrument only to its own explicitly associated source. A generated number or display name alone SHALL NOT authorize a Track binding.

#### Scenario: Reopen a linked Track

- **WHEN** a supported Track-owned voice is launched with a proved source and, optionally, a second independent Orchestra voice
- **THEN** its Mixer controls and Sends follow that Track in the existing session with the terminal Mixer after both writers

#### Scenario: Replace or detach the voice

- **WHEN** the Track is removed, its instrument is replaced or a strip loses its required source association
- **THEN** a stale proposal cannot retarget a voice even with a reused number or equal code and Undo can restore the earlier authority when the original ownership is proved
