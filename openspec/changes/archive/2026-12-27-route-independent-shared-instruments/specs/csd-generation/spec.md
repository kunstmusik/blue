## ADDED Requirements

### Requirement: Preserve independent numeric Orchestra sources in the shared Mixer

The shared companion SHALL accept two eligible numeric stereo Orchestra assignments with unambiguous independent strips and retain their compiled order for the performance. The Mixer SHALL run after both writers.

#### Scenario: Opposite ordering

- **WHEN** two eligible instrument assignments are linked to strips in reverse order and the shared launcher is prepared
- **THEN** the attachment, fader, gate and meter for each strip remain associated with the correct writer, including supported shared route edits and history

#### Scenario: Stale or ambiguous source

- **WHEN** the proposal loses an owner, reuses an identity or changes a required attachment during startup
- **THEN** Blue refuses the unproven shared layout without retargeting sound or changing project data
