## Context

The Orchestra row menu lacks Cut, standalone instrument file exchange and Replace with Generic. Users need to rearrange and exchange authored instruments without losing references or unsaved edits.

## Goals / Non-Goals

Support protected replacement and Cut through history, plus .binstr import and export using the existing GenericInstrument and BlueSynthBuilder transfer boundary. Defer additional instrument families to their own editing and transfer checks. Live replacement is Phase 101.

## Electron UI reference

Use packages/blue-app/src/renderer/components/workbench/panels/orchestra/ArrangementContextMenu.tsx, ArrangementPanel.tsx and main/main.ts at 9e2909f2f. The Phase 87 dark macOS Reference Sine screenshots at 1200×768 (100%) and 900×650 (120%), 2× backing, show a 176 px context menu. Keep Enable or Disable, Add Instrument with a chevron, Copy, Cut, Paste, Import…, Export…, Replace with Generic, Convert Generic to BSB and Remove in order with the same separators. Use the .binstr extension and default.binstr suggestion. The current GPUI path prompt has no native extension filter. Check the extension on read and confirm overwrites of selected files explicitly. Never replace a different file after appending the extension. The live Linked Signal study at both sizes showed Electron retaining orphaned automation references after Replace and Cut. Reject those cases instead. For import use the next available number after the largest assignment, with insertion at the clicked row’s successor, independently of clipboard gap constraints.

## Decisions

Replace the selected assignment’s contents with a default GenericInstrument while retaining the stable row, number and gate. Restore exact embedded opcode keys on undo. Use the existing reference checks to prevent broken links. Cut prepares a detached clipboard and deletes in one accepted command. Publish the clipboard only after success. File operations use detached XML and validate the project, target, revision, active host, draft and destination. New copies receive fresh identities. Preserve existing files on cancellation and error.

## Risks / Trade-offs

Preserve redo and the previous clipboard on rejected commands. Reject unsupported types, unresolved dependents, invalid XML or a stale picker. Do not execute imported code. Check extension handling and collisions after resolution. Keep original library resources independent of the project and file operations.

## Constitution and license review

Use original implementations within the existing Rust and GPUI license scopes. Use Electron as the behavior and visual reference. No copied third-party assets, dependency, notices or distribution changes. Keep canonical XML, typed document history and independent portable and desktop builds.
