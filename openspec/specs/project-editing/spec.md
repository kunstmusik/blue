# Project Editing Specification

## Purpose

Edit supported project fields through one Rust document. See the [target lifecycle and verification](evidence.md). [Session evidence](../host-execution/evidence.md#edit-and-save-lifetime) describes the desktop save boundary.

## Requirements

### Requirement: Typed project changes

The document SHALL expose detached data and validated, reversible patches for the title and any supported timeline GenericScore text. It MUST preserve the first-score convenience operation. The desktop host MUST group a committed edit under a semantic label, keep drafts separate and preserve identity and savepoint state through undo and redo.

#### Scenario: Combined edit

- **WHEN** a user changes the title and score text together and applies them
- **THEN** one undo restores both fields and their earlier dirty state and redo restores the edit

#### Scenario: Uncommitted text

- **WHEN** a user discards a pending draft
- **THEN** canonical data and history remain unchanged

### Requirement: Playback derives from committed state

The editing session MUST stop playback and invalidate generated CSD on commit, undo or redo. Failed regeneration MUST disable playback until recovery.

#### Scenario: Edit produces an invalid score

- **WHEN** regeneration fails after an edit
- **THEN** the session reports the failure and cannot play the previous snapshot

### Requirement: Explicit safe saving

GPUI MUST open projects read-only by default. Edit mode SHALL apply pending edits before staging canonical XML, check for changed source bytes, refuse symlinks and read-only files and move the savepoint only after successful atomic replacement.

#### Scenario: Competing writer

- **WHEN** an external update is detected before replacement
- **THEN** save fails with the external content intact and local edits available for recovery

#### Scenario: Late close confirmation

- **WHEN** the draft or committed revision changes while closing a dirty window
- **THEN** a stale confirmation cannot discard the new work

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
