## ADDED Requirements

### Requirement: Route shared main outputs through Subchannels

The shared Mixer SHALL preserve eligible main output paths through multiple Subchannels on reopen, including empty Subchannels within supported capacity.

#### Scenario: A main output converges with a Send

- **WHEN** the source main path and a Send converge through Subchannels listed in a different order from their dependencies
- **THEN** the Mixer processes the paths in dependency order, preserves authored control identity and renders Master last

#### Scenario: A saved or pending destination cannot be used

- **WHEN** a destination is missing, ambiguous, cyclic or changed after preparation
- **THEN** the invalid or stale graph cannot replace the confirmed one
