## ADDED Requirements

### Requirement: Follow new Send automation during playback

The desktop SHALL reconcile assignment, curve edits and release for an eligible confirmed Send added to a running ordinary Score. It SHALL preserve the sounding owner through refusal and use the current transport position without starting a new performance.

#### Scenario: Activate and release

- **WHEN** the composer assigns, edits, undoes and releases the Send lane during a held note
- **THEN** the contribution follows the acknowledged owner at the current beat and manual input resumes after confirmed release

#### Scenario: Reject stale work

- **WHEN** the owner changes, a preview is superseded, the pass ends or a late operation refers to an old target
- **THEN** the change cannot write to the new binding or defeat another owner's automation

#### Scenario: Change several controls before the next acknowledgment

- **WHEN** a gate, assignment, refused sibling edit, Undo and release arrive before the worker has finished the first delivery
- **THEN** matching edits retain their order and the released Send cannot remain under the old curve
- **AND** a rejected initial assignment cannot grant an unrelated queued point edit a new writer

#### Scenario: Undo a refused manual handoff

- **WHEN** the curve is deleted and the engine refuses to resume the stored manual value
- **THEN** Undo can reinstate that curve before or after the refusal reaches the desktop
- **AND** a subsequent confirmed release restores ordinary control
