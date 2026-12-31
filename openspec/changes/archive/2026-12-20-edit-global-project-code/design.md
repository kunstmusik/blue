## Context

Global code and tables are preserved by the compiler but lack the project editors used in Electron. Editing an instrument’s globals cannot replace project-wide authoring.

## Goals / Non-Goals

Expose project Tables, Global Orchestra and Global Score as three independently addressable workspace editors, through the Window menu and Cmd/Ctrl+4, 5 and 6. Preserve authored content, undo and projections. Handle Project Properties in a separate change. Track live code evaluation separately from text edits.

## Electron UI reference

Use packages/blue-app/src/renderer/components/workbench/panels/GlobalOrchestraPanel.tsx, GlobalScorePanel.tsx and TablesPanel.tsx at b71d9974a. Compare dark screenshots on macOS, 1200×768 at 100% and 900×650 at 120%, 2×. Check tab ownership, text mode, wrapping, gutter, completion, focus and keyboard navigation.

## Decisions

Use a single typed field operation with a stable project revision, compact inverse and per-field labels. Keep authored Csound whitespace. Derive CSD and next available table numbers from the current document. Each editor owns its buffer and focus. Route drafts through the existing commit, discard, save and frame lifecycle.

## Risks / Trade-offs

Do not overwrite one draft by publishing another. Preserve dirty state, redo on rejection and cancelled edits. Distinguish project code from instrument code. Never run scripts or send live engine commands as a side effect of typing.

## Constitution and license review

Use original implementations within the existing Rust and GPUI license scopes. Use Electron as the behavior and visual reference. No copied third-party assets, dependency, notices or distribution changes. Keep canonical XML, typed document history and independent portable and desktop builds.
