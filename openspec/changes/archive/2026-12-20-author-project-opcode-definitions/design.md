# Phase 77 — Project UDO authoring

## Context

Follow the Phase 75–76 ownership model. Preserve the existing project opcode order and private runtime keys, including across removal and undo. New entries receive fresh keys. Use one named command with validated targets and one private reversible record. Perform identity and reference checks before mutation. Preserve authored overloads and diagnose ambiguous destructive changes. Reject malformed JS input before binding conversion.

## Electron UI reference

Read `packages/blue-app/src/renderer/components/workbench/panels/udo/UdoWorkspacePanel.tsx`, UdoTable and UdoEditor at `5c9321622`. Compared running Electron screenshots from the unchanged Phase 76 baseline on macOS, dark 2×, project-udos.blue, 1200×768 at 100% and 900×650 at 120%. A plus Add button leads a 41 px bar above a four-column table. The second AdjustLevel row shows a disabled Push Down and enabled Push Up in the context menu. Remove follows transfer commands. A 12 px divider separates a 200 px list from Name and Style, then output and input fields, then Code and Comments. Use the same order, spacing, selection color and focus treatment. Provide Duplicate directly until clipboard transfer. Keep a compact list in short windows to avoid hiding the editor. No inert import, conversion or preview buttons.

## Decisions

The panel owns the selected key, editable fields, composition and splitter. Workbench checks owner, frame, target, revision and pending editor values before acting. Confirm deletion against the original target. Focus or geometry loss cancels unfinished splitter gestures. A split changes only presentation. Guard new commands from publishing another editor’s pending work. Replay from committed state. Keep external runtimes and engine lifecycle unchanged.

## Risks / Trade-offs

A name alone cannot identify an overload. Conservative caller checks may block edits that need explicit refactoring. Do not rewrite Csound by textual substitution. Label diagnostics and test unchanged XML on rejection.

## Constitution and license review

Original GPL-3.0-or-later code within existing Rust and GPUI scopes. Use Electron and the MIT data package as behavioral references. Keep existing notices, controls and assets. No new dependencies, external source or execution grants.
