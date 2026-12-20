# Phase 81 — UDO exchange and editor completion

## Context

Consult use-udo-actions.ts, UdoTable, UdoWorkspacePanel, udo-completion-scope and @blue/data parseUDOText. Keep XML the lossless format and label Csound source separately. No import executes Csound, scripts or host commands.

## Electron UI reference

Inspected `packages/blue-app/src/renderer/components/workbench/panels/udo/UdoTable.tsx` at `15517fc55` and Electron 3.0.0-beta.7 dark macOS 2× captures of the Reson 6 - Orch 3 instrument in reminiscences.blue at 1200×768 100% and 900×650 120%. Match the Import glyph and chevron after Add, Blue UDO and Csound UDO choices. Place Copy, Cut, Paste and Export in the selected row menu with separators and disabled states. Keep existing duplicate and reorder commands. Compare completion behavior to the Electron editor adapter. Use the existing GPUI input presentation.

## Decisions

The portable model owns validation, typed insertion, XML, Csound parsing and source formatting. Reuse the same typed, independent payload for clipboard and future library insertion. Preserve overloads, order, comments and retained fields or reject without changing the destination. Guard Cut like removal. One successful insertion is one operation. Resolve any effect draft row handles before OK. Keep the clipboard independent of text selection and of document lifetimes. The host owns native file dialogs and worker I/O. Validate document, selection, host and draft state when replies arrive. Stage exports, guard overwrites and do not publish late results to a new owner. Editing and completion must not grant new execution authority.

## Risks / Trade-offs

Diagnose malformed or incomplete source instead of partially importing it. A valid overload must remain discoverable when another declaration shares its name. Local signatures cannot leak into another instrument, effect or project. Only offer completion for the current editor and live scope. Exercise caret boundaries, focus and cancellation.

## Constitution and license review

Original GPL-3.0-or-later code in existing Rust scopes with current model and editor dependencies. TypeScript and Electron supply behavior references. Recheck any dependency or asset changes against scoped notices.
