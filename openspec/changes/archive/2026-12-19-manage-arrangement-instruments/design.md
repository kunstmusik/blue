# Phase 43 design

## Context

Composers need to build and revise a working Orchestra from the arrangement, independently of the selected code or comments tab.

## Electron UI reference

Inspected the running Electron build and source at `598dafeb1` (last Electron package change `de8c8f666`), especially `packages/blue-app/src/renderer/components/workbench/panels/OrchestraPanel.tsx`, `orchestra/ArrangementPanel.tsx`, `orchestra/InstrumentEditorPanel.tsx`, `orchestra/GenericInstrumentEditor.tsx`, `orchestra/arrangement-table/arrangement-columns.tsx` and theme styles. Captured disposable copies of `skills/blue-projects/assets/example.blue`, `examples/soundObjects/pianoRoll.blue` and `examples/features/blueLiveMidi.blue` on macOS, dark theme, 100% zoom and 2× scale at 1200 × 768 and 900 × 650. Orchestra opens on demand with the first assignment selected.

The 300 px arrangement pane has a 48 px header, uppercase title and count, + Add, Use / Instr ID / Instr Name columns, checkboxes and 35 px rows on black. A 12 px divider precedes the editor. Instrument Editor / Comments and Instrument / UDO / Global Orc / Global Sco each use a 35 px strip with a 2 px accent underline. Code has a 12 px inset, line numbers and 13 px monospace type. Comments use a 16 px inset. Measured panel header #10192a, label header #16213e, border #0f3460, editable values #0a0f1a, text #dbe2ef, muted #9aa8c2 and accent #6b9ee8. Compare with auxiliary docks closed for equivalent editor width and check default GPUI docks independently.

Observed in Electron that + Add opens a 180 px menu, an added GenericInstrument keeps the prior selection, and changing ID sorts the rows. Right-click uses a 176 px menu on #1e1e3a. Copy and Paste preserve code and comments. A paste without an available numeric gap is disabled. Use the same order for supported commands.

## Decisions

Keep structural actions bound to a stable row and document revision. Use the existing project command owner for labels, playback invalidation, diagnostics, history and publication. A pending text edit must be handled before a conflicting structural command. Keep the clipboard detached and local to the project session. Preserve the active assignment when sorted, use the first remaining row on deletion, and keep other instrument types intact. Inline edits commit once on Enter or blur and cancel on Escape. Reject invalid IDs or unsafe dependencies explicitly. Route text shortcuts to focused inputs. Do not change generic Csound score text automatically when a user changes an ID.

The Orchestra view owns the clipboard and one inline edit. A field token prevents late Enter or blur events from applying a replacement edit. The workbench settles that field before a new pointer action captures the assignment key, document revision, host window and root. While text composition is active, defer publication. A competing project draft leaves both inputs available for recovery. A stale menu cannot target a new row or another frame.

Use the existing Rust document allocator to answer insertion availability without cloning or mutating history. Recheck on submission. No change to the WASM wire or project format. Offer only implemented creation and clipboard types. Other instrument editors, library transfers, MIDI routing and live replacement have separate dependencies. Validate a newly authored and saved instrument with a silent Blue Engine render from reopened data.

## Risks and recovery

Keep a single project editor, history, pending draft and player. Only the owner may accept callbacks for live panels. Exercise loss of focus, stale requests, close and recovery. Roll back the desktop change independently of project data.

## Constitution and license review

Reviewed the UI, ownership and lifecycle boundaries before research and after design. Original GPL-3.0-or-later desktop code. Internal Electron serves as the behavioral and visual reference. Use the pinned Apache-2.0 GPUI and Kit APIs with existing notices. No imported source, assets or changes to project execution.
