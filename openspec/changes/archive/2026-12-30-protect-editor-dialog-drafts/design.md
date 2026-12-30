## Context

The desktop's Body dialog helper inherits Kit's default outside dismissal. Electron's TempoMapEditorDialog, NoteProcessorCodeModal and MissingAudioAssetsModal also allow backdrop dismissal. Blue deliberately requires an explicit decision for draft safety. Keep the existing automation color chooser opt-in and the Code Repository prompt as visual precedent. No editor frame changes. The new plain Kit title retains the accessible name and the message and buttons use Body.

## Goals / Non-Goals

Protect local work without committing or validating it on dismissal. Do not change project-level close policy or add confirmations to short decisions.

## Decisions

Each editor identifies unsaved changes from its own buffers and staged content. A shared confirmation targets the initiating dialog in the same window. Keep Editing is focused first. Escape dismisses only the confirmation. Close children before parents on scope retirement. A pending audio choice or validation loses publication rights when cancellation begins. Keeping the draft preserves previously accepted local choices.

## Risks / Trade-offs

Invalid input still needs protection. An effect with staged operations may conservatively prompt after compensating edits. Nested code and the outer chain have distinct baselines. Compare rendered interaction with the existing desktop prompt and record any unavailable visual checks.

## Constitution and license review

Original GPUI changes under GPL-3.0-or-later within the existing desktop. No dependencies, assets or third-party source added.

## Electron UI reference

At 9e26a0e7e see `packages/blue-app/src/renderer/components/workbench/panels/MissingAudioAssetsModal.tsx`, `score/TempoMapEditorDialog.tsx` and `score-object/note-processors/NoteProcessorCodeModal.tsx`. Their outside dismissal is the deliberate difference described above. Matched screenshot baseline pending at normal zoom and the same viewport, theme and project.
