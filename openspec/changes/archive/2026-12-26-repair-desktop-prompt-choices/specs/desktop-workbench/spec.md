## ADDED Requirements

### Requirement: Reliable in-window prompt choices

Blue SHALL let users activate each displayed in-window prompt choice independently by pointer and keyboard. Each activation MUST deliver its original choice exactly once. Prompt input MUST remain isolated from the underlying window.

#### Scenario: Cancel a dirty project decision

- **WHEN** the user clicks Cancel or presses Escape during a save-before-close, quit or replacement prompt
- **THEN** the prompt dismisses, the pending transition stops and the dirty project and drafts remain available
- **AND** no save, picker or discard occurs and the user can request the transition again

#### Scenario: Proceed without saving

- **WHEN** the user activates Don't Save on a current dirty project prompt
- **THEN** Blue continues only the requested transition for that owner, subject to remaining checks
- **AND** it neither opens a save picker nor writes the project, and other owners retain their own decisions

#### Scenario: Save deliberately

- **WHEN** the user selects Save
- **THEN** Blue continues only after successful publication, using Save As for untitled or recovered work
- **AND** a cancelled picker, invalid draft, conflict or failed write leaves unresolved edits available

#### Scenario: Modal pointer and keyboard input

- **WHEN** an in-window prompt covers active controls, including at increased zoom or with long detail text
- **THEN** its choices remain reachable throughout their visible button areas and Tab and Shift+Tab move visible focus within the prompt
- **AND** Enter or Space activates the focused choice, Escape uses the explicit Cancel choice when present, and background clicks, aborted presses and key repeats cannot trigger another action

#### Scenario: An answer loses authority

- **WHEN** the prompt is abandoned or a reply belongs to a retired owner, superseded request, changed revision or changed draft
- **THEN** it cannot save, discard, close or replace a project or dismiss a newer prompt
- **AND** any surviving owner remains usable without a stuck prompt or quit pass
