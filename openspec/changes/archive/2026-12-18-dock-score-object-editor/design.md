## Context

Java Blue `3ca3f40579c48a023299a68130d8ab6b9e950974` uses `GenericScoreEditor` with the Csound score MIME editor and local undo. Electron Blue `d88265794` selects a Csound score mode in `CodeBackedScoreObjectEditor.tsx` inside `ScoreObjectEditorPanel.tsx`. The native starter showed how tightly the old form constrained score columns. The portable XML, JS and WASM contracts remain unchanged.

## Goals and limits

Provide wide, dockable GenericScore editing with line numbers, highlighting and a clear selected object label. Reuse the existing GPUI input and Csound grammar. Keep the explicit Apply, Discard and Save boundary. No new preview action, piano roll, clip editor or structural edits.

## Decisions and lifecycle

- The workbench owns a single pane for projects with an editable target. Put it first in the bottom dock alongside Output. Keep title and the numbered target list in Project details. The timeline and list use the same target IDs. Resolve a dock by its current panel identity after dragging.
- The panel observes the preview and renders the draft's editor. Keep the editor entity through layout changes. A committed score text change retires the old draft handle so a stale writer cannot modify the next revision. Transfer selection and scroll to the new buffer for that target. Local text undo restarts at this boundary. Project history owns the committed edit. Undo, redo, discard and target changes bind to canonical text. A different target with identical content needs its own editor state.
- Reveal and focus only after the current prompt accepts a selection. Stale responses and failed Apply leave the existing draft and selected tabs intact. Reset layout and application zoom preserve input. Keep the existing output and diagnostics available in unsupported and read-only views.

## Risks and review

Constrained windows and user-moved tabs can hide the caret. Test selection and cancellation with hidden docks, zoom, replacing Output and moving a panel. Verify history and generation with the existing native tests and check the real app. Constitution, lifecycle and licensing reviewed before and after design. Original code in the same GPL-3.0-or-later scope reuses the pinned GPUI Kit and Csound grammar with existing notices. No source copied and no distribution changes.
