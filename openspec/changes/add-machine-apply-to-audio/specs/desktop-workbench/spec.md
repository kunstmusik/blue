## ADDED Requirements

### Requirement: Apply to Audio in the Machine editor

The Machine editor SHALL offer Apply to Audio for Audio and Both Machines and show whether the running pass has the current instrument.

#### Scenario: Pending and applied

- **WHEN** a user edits the code of a Machine in the running pass and presses Apply to Audio
- **THEN** the editor shows that changes are pending, then that the instrument was applied

#### Scenario: Failure

- **WHEN** the replacement is rejected
- **THEN** the editor shows the reason and how to recover, and the message can be dismissed and shown again

#### Scenario: Nothing to apply to

- **WHEN** playback is stopped or the pass does not contain the Machine
- **THEN** the button is disabled and its title says why
