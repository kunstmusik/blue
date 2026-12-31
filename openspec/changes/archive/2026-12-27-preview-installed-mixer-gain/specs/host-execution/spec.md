## ADDED Requirements

### Requirement: Scope a live preview to an installed gain

The Score host SHALL accept a transient numeric gain only for the current confirmed enabled processor and binding. The engine SHALL prevent earlier queued previews from superseding a later adopted value for the same port.

#### Scenario: Cancel a preview

- **WHEN** a valid preview is followed by restoration on the same current owner
- **THEN** the original value resumes without restarting playback or committing an edit

#### Scenario: Commit during rapid adjustment

- **WHEN** a value supersedes queued previews and a further revision is adopted
- **THEN** no older preview can overwrite the committed value
- **AND** other independent control writes continue to apply

#### Scenario: Roll back or bypass while cancelling

- **WHEN** a queued cancellation competes with an adoption that fails
- **THEN** the earlier confirmed owner can still receive the restoration
- **AND** resuming from bypass stages the authored value even if bypass fenced a cancellation

#### Scenario: Open a gate while the preview queue drains

- **WHEN** a retained gain has queued previews and the host publishes a different routing change
- **THEN** the first adopted block uses the authored value even when the queued cancellation has yet to execute

#### Scenario: Connect to an earlier engine

- **WHEN** the peer lacks ordered preview delivery
- **THEN** committed gain installation remains available without granting a preview handle

#### Scenario: Reject a previous handle

- **WHEN** a writer retains a handle after replacement, bypass, removal or a new pass
- **THEN** the host refuses the write without targeting a successor processor
