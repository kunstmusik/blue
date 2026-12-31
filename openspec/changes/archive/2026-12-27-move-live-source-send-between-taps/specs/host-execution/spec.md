## ADDED Requirements

### Requirement: Confirmed source Send tap moves

The managed Score session SHALL accept a qualified single source Send tap move at a control boundary, preserve the held performance and retain the last confirmed placement after refusal. A topology change of an enabled Send MUST receive one 10 ms Master correction.

#### Scenario: Adopt a tap change under a held note

- **WHEN** the composer moves a sole compiled Post Send to Pre on its original source and the engine confirms the revision
- **THEN** the return receives the signal before the fader and a new amount preview addresses the same Send
- **AND** cancelling that preview restores the committed amount and Undo restores the Post contribution

#### Scenario: A refused move loses its owner

- **WHEN** the engine refuses a move and the Send disappears before an unrelated return edit
- **THEN** the running projection retains the confirmed tap, amount, destination and enabled state
- **AND** an unrelated supported change may still be adopted

#### Scenario: Reconcile a stale preview write

- **WHEN** a control write requests a status refresh
- **THEN** a retry requires the acknowledged chain sites and writer ownership, including any confirmed tap move
- **AND** a different reported site fences the retry
