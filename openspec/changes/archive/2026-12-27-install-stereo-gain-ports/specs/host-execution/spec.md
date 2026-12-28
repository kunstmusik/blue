## ADDED Requirements

### Requirement: Control the lanes of a single installed gain independently

An eligible ordinary Score host SHALL admit a qualified manual two-knob Master Post stereo gain as one processor with two independent ports. The processor SHALL preserve the left and right binding identities through publication, bypass and history.

#### Scenario: Install and change a lane

- **WHEN** the composer installs a gain with distinct left and right scalars and changes only one
- **THEN** the first audible image uses both authored values and subsequent changes affect only the matching lane

#### Scenario: Restore authority and sound

- **WHEN** the composer cancels a preview, undoes a committed change or resumes the processor after bypass
- **THEN** both lanes reflect their own current committed bindings without restarting the pass

#### Scenario: Reject an ambiguous control

- **WHEN** either binding is missing, ambiguous, unsupported or stale
- **THEN** the host refuses the unsafe operation without redirecting a write to another port
