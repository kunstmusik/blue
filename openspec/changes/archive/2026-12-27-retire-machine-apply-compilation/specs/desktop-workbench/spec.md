## MODIFIED Requirements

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

#### Scenario: Compare a visible draft to the running Machine

- **WHEN** the composer edits Instrument, Always On, Global Orc or Global Sco during an eligible pass
- **THEN** the editor SHALL show Modified for source different from the confirmed instrument, independent of the project savepoint, and clear the indication on returning to that source
- **AND** observing a draft MUST NOT execute code, request permissions, submit a replacement or change history
- **AND** comments, Score generation text and immediate channel values alone do not mark the instrument modified

#### Scenario: Continue editing while an earlier replacement is pending

- **WHEN** a source shows Applying and the composer types another version
- **THEN** the new version shows Modified and another submission is blocked until the earlier request resolves or the pass ends
- **AND** the earlier receipt cannot confirm, reject or submit the new version

#### Scenario: Identify the affected version

- **WHEN** the submitted version fails or requires restarting playback
- **THEN** the matching visible source shows Failed or Next Play with its reason and dismissing the reason preserves the indication
- **AND** a stale compilation result cannot label another revision, placement or playback pass

#### Scenario: Retire a run during Machine compilation

- **WHEN** a running Machine Apply compilation outlasts the playback run because the run finishes, fails or is stopped
- **THEN** Player SHALL signal cancellation to every pending Machine compilation for that run on retirement without waiting for a host response
- **AND** a late reply MUST NOT affect another run, including a new Apply for the same placement and revision
- **AND** the playback outcome SHALL remain the outcome of the retired run
