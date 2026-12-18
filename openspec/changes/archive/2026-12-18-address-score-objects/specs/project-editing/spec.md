## ADDED Requirements

### Requirement: Addressable score edits

The document SHALL expose stable document-local targets for supported GenericScore objects. A patch MUST require a matching document, target and revision and fail atomically on stale input.

#### Scenario: Second of two similar objects

- **WHEN** a user commits an edit to the second of two equally named scores
- **THEN** only the selected score changes, undo and redo preserve both identities and save and reopen preserve the result

#### Scenario: Replaced document

- **WHEN** a draft refers to an object in a previously opened project
- **THEN** applying it fails without changing history or playback

### Requirement: Target-bound drafts

Changing selection with a pending draft SHALL require an explicit decision. Selection and draft state MUST remain outside canonical XML and project history.

#### Scenario: Cancelled switch

- **WHEN** a user cancels switching away from a modified score
- **THEN** the original target, text and focus remain and no history entry is added

### Requirement: Scalable score geometry

New score controls SHALL use rem-relative sizing or a shared conversion for pixel-only APIs. Pointer targets and paints MUST use the same resolved geometry.

#### Scenario: Changed rem baseline

- **WHEN** a score row is laid out with a larger rem baseline
- **THEN** the row scales and clicking its visible center selects the same object without changing timeline or editor zoom

## MODIFIED Requirements

### Requirement: Typed project changes

The document SHALL expose detached data and validated, reversible patches for the title and any supported timeline GenericScore text. It MUST preserve the first-score convenience operation. The desktop host MUST group a committed edit under a semantic label, keep drafts separate and preserve identity and savepoint state through undo and redo.

#### Scenario: Combined edit

- **WHEN** a user changes the title and score text together and applies them
- **THEN** one undo restores both fields and their earlier dirty state and redo restores the edit

#### Scenario: Uncommitted text

- **WHEN** a user discards a pending draft
- **THEN** canonical data and history remain unchanged
