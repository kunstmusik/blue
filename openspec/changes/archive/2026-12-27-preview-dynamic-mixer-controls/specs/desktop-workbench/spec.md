## ADDED Requirements

### Requirement: Preview the acknowledged return or Send

During an eligible stereo Score pass the desktop SHALL route transient return and Send previews through the current confirmed control binding. Only the authored edit SHALL enter project history.

#### Scenario: Preview then commit or cancel

- **WHEN** a composer drags a newly created return level or Send amount after admission
- **THEN** a preview reaches that control and cancellation restores its sounding value
- **AND** a completed gesture commits once and follows normal undo and redo

#### Scenario: Overtaken gesture

- **WHEN** an owner is replaced, removed, refused or a run retires during a drag
- **THEN** pending previews cannot write to a reused address, later replay or unconfirmed graph
- **AND** delivery failure leaves the project recoverable
