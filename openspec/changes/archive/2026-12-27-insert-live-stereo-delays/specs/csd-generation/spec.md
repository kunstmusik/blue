## ADDED Requirements

### Requirement: Private live insertion of a bounded stereo delay

A qualified live Master Post projection SHALL support adding and removing the closed stereo cross-feedback delay during ordinary Score playback. Each distinct enabled entry MUST have its own processor. Fixed and routed projections MUST preserve the startup clock, independent dependencies and owner identities. Ordinary project serialization and CSD generation MUST remain independent of live storage.

#### Scenario: Insert two equal delays after startup

- **WHEN** a composer adds a qualified delay to an empty eligible rack and duplicates it
- **THEN** the projection supplies independent private instruments with the parsed cross-feedback and dry paths
- **AND** moving either entry preserves each surviving owner's memory and does not compile it again

#### Scenario: Bypass and retirement differ

- **WHEN** an installed delay is bypassed and enabled again
- **THEN** it fades dry over 10 ms, pauses after the fade and resumes its retained state with a wet ramp
- **AND** a newly inserted disabled delay needs no processing slot until it is enabled

#### Scenario: Restore after confirmed removal

- **WHEN** Undo restores a delay after its removal was adopted, even during its 10 ms fade
- **THEN** the restored entry uses its original project identity and settings with fresh DSP memory and fades in from dry
- **AND** the former owner retires safely without resetting surviving processors or replaying held notes

#### Scenario: Decline an unsafe or unconfirmed change

- **WHEN** a definition or dependency is unsupported, the startup clock differs, capacity is exhausted or preparation is cancelled before adoption
- **THEN** no substitute identity processor or partial chain is installed
- **AND** the last confirmed sound remains authoritative and a subsequent valid proposal can reuse its surviving owners

#### Scenario: Reject an altered fixed projection

- **WHEN** a caller submits a raw rack, an altered key or processor, a different startup's projection or a mismatched revision
- **THEN** the host refuses the proposal before allocating a token or publishing a change

#### Scenario: A speculative delay never ran

- **WHEN** a new delay was only projected or was inserted disabled without a processor and its definition changes before first activation
- **THEN** the qualified new definition can enter the rack
- **AND** an already acknowledged processor cannot change definition through this path

#### Scenario: A deferred definition cannot block an independent Master mute

- **WHEN** a new delay has been acknowledged, its definition changes under the same key and a routed Master mute follows
- **THEN** the desktop and host retain the confirmed rack while applying the mute to the current run
- **AND** the desktop reports that the definition waits for the next Play without recording it as audible

#### Scenario: Retry a refused insertion before changing a gate

- **WHEN** a combined rack and route change has been definitely refused for lack of slots and the same revision is retried
- **THEN** the retry cannot apply just the route
- **AND** a later independent gate edit can use the confirmed rack without claiming adoption of the refused processor
