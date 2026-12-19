# Phase 42 design

## Context

The existing Orchestra view displays one body and an assignment list. Composers need to move between an instrument's code, global text and comments without losing pending edits or switching the wrong assignment.

## Electron UI reference

Inspected the running Electron build and source at `598dafeb1` (last Electron package change `de8c8f666`), especially `packages/blue-app/src/renderer/components/workbench/panels/OrchestraPanel.tsx`, `orchestra/ArrangementPanel.tsx`, `orchestra/InstrumentEditorPanel.tsx`, `orchestra/GenericInstrumentEditor.tsx`, `orchestra/arrangement-table/arrangement-columns.tsx` and theme styles. Captured disposable copies of `skills/blue-projects/assets/example.blue`, `examples/soundObjects/pianoRoll.blue` and `examples/features/blueLiveMidi.blue` on macOS, dark theme, 100% zoom and 2× scale at 1200 × 768 and 900 × 650. Orchestra opens on demand with the first assignment selected.

The 300 px arrangement pane has a 48 px header, uppercase title and count, + Add, Use / Instr ID / Instr Name columns, checkboxes and 35 px rows on black. A 12 px divider precedes the editor. Instrument Editor / Comments and Instrument / UDO / Global Orc / Global Sco each use a 35 px strip with a 2 px accent underline. Code has a 12 px inset, line numbers and 13 px monospace type. Comments use a 16 px inset. Measured panel header #10192a, label header #16213e, border #0f3460, editable values #0a0f1a, text #dbe2ef, muted #9aa8c2 and accent #6b9ee8. Compare with auxiliary docks closed for equivalent editor width and check default GPUI docks independently.

## Decisions

Use the stable assignment selection and revision-bound text operation. ProjectEditor owns instrument buffers alongside the title and score. Reuse unchanged buffers and keep the active tab and cursor on save. A switch, close or save checks every pending value, including hidden tabs. Retain the existing explicit Apply and Discard workflow for one combined project history entry. Prevent stale prompts and floating-window callbacks from retargeting another buffer. Reuse the current viewport and editor, preserving syntax highlighting, selection, tab stops, copy, paste and local undo.

Match the reference geometry with rem-based styling, a resizable divider and constrained layouts. Use the current Kit tab chrome. Embedded UDOs are inspectable text until shared UDO authoring lands. Other instrument classes retain their own data and have no Generic editor. Keep live instrument replacement and BSB controls separate. Row commands and inline fields land in the next change, so omit inactive command placeholders. The divider remembers a view-local size per orientation. A short or narrow window can scroll both axes. Protect a usable center area when the bottom score editor competes for space. Comments use plain text typing. Keep the Kit buffer and local undo when moving between frames. Kit registers blur against the original window, so bound idle caret timers through its application theme and group Orchestra typing for at most 500 ms between edits.

## Risks and recovery

Keep a single project editor, history, pending draft and player. Only the owner may accept callbacks for live panels. Exercise loss of focus, stale requests, close and recovery. Roll back the desktop change independently of project data.

## Constitution and license review

Reviewed the UI, ownership and lifecycle boundaries before research and after design. Original GPL-3.0-or-later desktop code. Internal Electron serves as the behavioral and visual reference. Use the pinned Apache-2.0 GPUI and Kit APIs with existing notices. No imported source, assets or changes to project execution.
