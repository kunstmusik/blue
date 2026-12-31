## ADDED Requirements

### Requirement: Edit live Score topology from the Mixer

The workbench SHALL use the dynamic routing companion on qualified regular stereo Score passes starting without returns or Sends. It MUST keep existing channel writers, pending controls, delivery failure reporting and project history independent of run-local bus identities.

#### Scenario: Build a return on a running pass

- **WHEN** a composer adds a return, chooses its level and directs an existing source or a new Send to it
- **THEN** the active pass receives the qualified paths, including subsequent Send moves and copies, without a false replay notice
- **AND** Undo and Redo restore the authored commands and reconcile audio using current ownership

#### Scenario: Unsupported or overtaken edit

- **WHEN** a pass lacks the companion, the new mix is incompatible, or delivery is refused
- **THEN** the authored edit stays undoable, prior sound is protected and the desktop distinguishes deferred or failed delivery
- **AND** stale results cannot authorize the next edit or send a preview to another owner
