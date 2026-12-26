## ADDED Requirements

### Requirement: Literal Score Machine clips

Clips SHALL accept a direct SCORE Machine with CSOUND_SCORE notes targeting existing eligible instruments and no execution dependency.

#### Scenario: Processor order

- **WHEN** a Track retargets literal Machine notes and applies a numeric processor
- **THEN** initial and incremental events match the transformed Score and share timing and limits

#### Scenario: Ineligible Machine

- **WHEN** a Machine needs scripting, private audio or an unresolved target
- **THEN** preflight names the clip and refuses it without calling a host or changing Blue Live eligibility
