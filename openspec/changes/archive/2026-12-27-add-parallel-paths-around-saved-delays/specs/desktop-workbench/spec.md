## ADDED Requirements

### Requirement: Parallel Sends beside a saved Subchannel delay

During a supported shared run the Mixer SHALL admit an additional manual path from a source to a new Subchannel without replacing an existing Send or its retained stereo delay.

#### Scenario: Apply a parallel Send

- **WHEN** a composer adds an empty Subchannel, adds a source Send and adjusts its amount
- **THEN** both manual controls keep independent levels and the original delay continues on its own channel

#### Scenario: Remove or restore a path

- **WHEN** a new path is removed or restored through history, or a protected owner cannot be changed live
- **THEN** the documented controls reflect confirmed owners only and the held source remains usable through rejection and recovery
