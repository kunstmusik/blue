## Context

Authors need to choose the streams and mappings before opening a project.

## Goals / Non-Goals

Show stream settings for a selected MIDI file and open an independent unsaved project after validation and confirmation. Test rejection, cancellation, stale dialogs, selection and subsequent editing with undo and reload.

## Electron UI reference

Compare packages/blue-app/src/renderer/components/workbench/panels/MidiImportDialog.tsx and MidiImportStreamTable.tsx at 95878ca39. Capture the same MIDI import with dark macOS settings and compare screenshots at 1200×768 / 100% zoom and 900×650 / 120% zoom at 2×. Check mapping columns, selection defaults, trim help, validation, keyboard access and footer actions. Record differences.

## Decisions

The selecting workbench owns the dialog and the conversion until confirmation. A closed window cannot open the result. Import starts a document and does not add an undo step to an unrelated project.

## Risks / Trade-offs

Cancel — When the user cancels the dialog, no new project opens and no current project changes.

Confirm — When valid settings are confirmed, the new project contains the selected layered notes and tempo, ready for ordinary editing and undo.

## Constitution and license review

Original work in the existing GPL-3.0-or-later scope. No new runtime, build or packaging dependencies, helper operations, Node launches or assets. Existing notices apply.
