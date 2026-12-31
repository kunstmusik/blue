## ADDED Requirements

### Requirement: Attribute compiled parameters to instrument and mixer owners

Playback preparation SHALL associate every supported compiled control with its intended project owner and update policy. The compiler MUST preserve existing output for unchanged projects and report unresolved required bindings before returning playable output.

#### Scenario: Same captions and independent owners

- **WHEN** a project contains a BSB instrument, a Track instrument, same-name effects, a send and a mixer gain
- **THEN** reachable supported controls resolve in deterministic reference order to independent destinations, and reordering owners and reloading still attributes each curve to its intended control
- **AND** generated score events use the intended Track instrument without overwriting an arrangement target

#### Scenario: BlueX7 automation

- **WHEN** a supported BlueX7 parameter is automated and the project is generated for disk, realtime and bound playback
- **THEN** the generated definitions, initialization and parameter bindings match the live reference for their respective profiles and distinguish next-note from active changes
- **AND** an unsupported binding returns a diagnostic without altering the saved line
