# Project Editing Specification

## Purpose

Edit supported project fields through one Rust document. [Session evidence](../host-execution/evidence.md#edit-and-save-lifetime) describes the desktop save boundary.

## Requirements

### Requirement: Typed project changes

The document SHALL expose detached data and validated, reversible patches for title and first GenericScore text. The desktop host MUST group a committed edit under a semantic label, keep drafts separate and preserve identity and savepoint state through undo and redo.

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
