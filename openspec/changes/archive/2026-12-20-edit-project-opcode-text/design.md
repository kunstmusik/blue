# Phase 75 — Project UDO text

## Context

At `8c4e149fe`, Electron's `packages/blue-app/src/renderer/components/workbench/panels/udo/UdoEditor.tsx` edits Code and Comments separately. The UDO table retains overloads. Follow `packages/blue-data/src/opcodes/opcode-definition.ts` and its containing list for declaration style, ordering, whitespace, serialization and rendering. Use a project with classic and modern definitions of AdjustLevel.

## Goals / Non-Goals

Expose and edit existing project bodies and comments. Preserve signature, name, style, order and every embedded definition. Leave signature edits, creation, removal, reordering, conversion, tests on a running engine and library transfers for separate changes.

## Decisions

- The document allocates project opcode identities in the existing runtime index, independently of authored data and after existing keys. Return `projectOpcodeState()` with document, revision and ordered opcodes. Each row has id, name, style (CLASSIC or MODERN), outTypes, inputs (the active input field), code and comments.
- `applyProjectOpcode({ document, revision, id, code?, comments? })` requires at least one text field. Empty text clears a field. Strictly reject malformed shapes, explicit nulls, invalid XML characters, wrong documents, stale revisions and missing targets. Validate both fields before publication. No implicit trimming or style conversion.
- Route through `ProjectOperation::ProjectOpcode`, opaque inverse replay and `ChangeKind::ProjectOpcode`. An identical replacement leaves redo, generation and playback untouched. A real replacement invalidates playback conservatively, including comments, since this first slice has no live definition delivery. Hosts decide when to play again.
- Native Rust, the reference driver and WASM use the same preparation and validation. No edits to Electron. No new document state in the wrapper.

## Risks / Trade-offs

Overloads can share names and signatures. Never reconcile by text. A fresh load creates new keys. Preserve code separators through XML and distinguish retained source from compilation validity. Csound syntax errors remain authorable. Withdrawing the adapter leaves existing XML loadable.

## UI scope

No visible change. Phase 76 will connect the operation to the desktop panel. This change establishes the document and history contract first.

## Constitution and license review

Original GPL-3.0-or-later Rust and JS bridge work in the current scope. Read Blue's GPL Electron source and MIT opcode behavior in place. The original fixture uses the same project license. No new assets, dependencies, copied code, format migration, runtime privilege or notice changes.
