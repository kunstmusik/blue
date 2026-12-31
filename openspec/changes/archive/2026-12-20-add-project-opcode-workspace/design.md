# Phase 76 — Project UDO workspace

## Context

The portable model owns an ordered projection and a validated operation that changes one existing UDO. Workbench owns its project, panes, native frames, history and Player.

## Goals / Non-Goals

Allow single selection and text edits for project definitions, including same-name overloads. Keep name, style and signature informational. Multi-selection, Add, Import, transfer menus, editable signatures, Test Opcode and embedded lists follow in their respective changes. Do not install inactive commands that appear enabled.

## Electron UI reference

The source at `8c4e149fe` matches the relevant Electron implementation at `de8c8f666`. Use `packages/blue-app/src/renderer/components/workbench/panels/UserDefinedOpcodePanel.tsx`, its `udo/UdoWorkspacePanel.tsx`, `udo/UdoEditor.tsx` and `udo/UdoTable.tsx`. Captured the running Electron beta.7 on macOS, dark appearance at 2×, with `rust/fixtures/project-udos.blue`. At 1200×768 and 100% zoom, Window → Editors → UDOs opened a center tab. With no selection the lower pane reads “Select a single UDO to edit its properties.” The upper 200 CSS pixels include a 41 pixel bar with plus Add and tray Import with chevron. A dark table shows Name, Style, Out Types, In Types / Input Args. The two AdjustLevel rows have distinct CLASSIC and MODERN badges and a blue selection tint. A 12 pixel split separates the list from the definition.

Opcode Name, Style and the blue Test Opcode action with play glyph precede the equal-width Out Types and In Types or Input Arguments fields. Code and Comments have a blue active underline. Code uses numbered Csound syntax, Comments plain text. At 900×650 and 120% zoom the default split clips the editor under the bottom rail. Preserve the order, palette and density while allowing a constrained list or scrolling to keep the text reachable. Omit unavailable actions in this slice. Keep the Blue Cmd/Ctrl+3 shortcut alongside the Electron menu.

## Decisions

- Use one on-demand center panel per editable project in the existing registry. Reuse dock, focus, floating and preference handling. A hidden tab never creates a second definition or project.
- Keep an ordered projection and single selected identity. The view owns draft buffers and selection. Retain Code and Comments independently, preserving tabs, newlines and untouched fields. Rebuild from committed data only when the source changes. Avoid reading the complete list in every render. The coordinator validates panel, document, revision, target and editor identity on delayed events.
- Send at most one typed text operation for an accepted draft. Use existing command, history and explicit replay paths. Settle before switching definitions, saving, playing or closing. Keep a blocked draft recoverable. Protect composition, editor-local undo and the project redo branch. Cancelling the text must never create a history step. Competing drafts cannot silently replace each other.

## Risks / Trade-offs

A tab change can race blur, focus transfer or a late callback. Test different projects and detached windows. Verify that undo and redo refresh the displayed overload and that a stale callback cannot resurrect its text. Withdrawing the view leaves the model and saved projects intact.

## Constitution and license review

Original GPL-3.0-or-later GPUI work in the current app scope. Use the existing editor, theme and icon set. Electron is an in-tree behavioral and visual reference. No copied source or new dependencies, file format, notices, execution or device grants.
