## MODIFIED Requirements

### Requirement: Literal Score Machine clips

Clips SHALL accept a direct SCORE Machine with CSOUND_SCORE notes targeting existing eligible instruments and no execution dependency.

#### Scenario: Processor order

- **WHEN** a Track retargets literal Machine notes and applies a numeric processor
- **THEN** initial and incremental events match the transformed Score and share timing and limits

#### Scenario: Ineligible Machine

- **WHEN** a Machine needs scripting, unsupported private audio or an unresolved target
- **THEN** preflight names the clip and refuses it without calling a host or changing Blue Live eligibility

## ADDED Requirements

### Requirement: Private Audio Machine clip targets

Clips SHALL assign each eligible direct Audio Machine its own finite private note and render-only BSB target on a dry script-free synth graph.

#### Scenario: Local voice and disabled reservation

- **WHEN** an Audio Machine with a fixed body shares a Track with a Track instrument and an Orchestra number is disabled
- **THEN** Check Playback and launch agree, the private note targets neither reserved number and canonical reload preserves its timing and generated fields

#### Scenario: Private number isolation

- **WHEN** a public Score or clip note tries to address a private bin number
- **THEN** generation refuses that target and the private assignment cannot be selected as a MIDI instrument

#### Scenario: Unsupported dependencies

- **WHEN** a private Machine needs controls, global sections, helpers, embedded UDOs, processors, enabled mixer routing or a script-dependent graph
- **THEN** Check Playback reports a blocker and preparation refuses before dispatching a script

#### Scenario: Local errors during a selected check

- **WHEN** an enabled mixer or an exhausted instrument range prevents a private Machine claim, including a disabled assignment with more digits than the parser accepts
- **THEN** the private bin reports a blocker, the complete launch fails and an unrelated literal Machine can still pass its selected check and refresh
- **AND** no private target exceeds 2147483647
