## Context

Machine UDOs need placement-local access with independent project scope.

## Goals / Non-Goals

Allow editing the private opcode collection of an editable Machine through typed history and the UDO tab. Check lock state, validation, project scope, isolation, canonical reload and undo.

## Electron UI reference

At 4f3e0ebe9 compare packages/blue-app/src/renderer/components/workbench/panels/score-object/editors/MachineEditor.tsx and MachineAutomationControls.tsx, BSBInterfaceEditor and BSBUDOPanel. Match the Electron macOS 2× screenshots at 1200×768 and 100% zoom and 900×650 and 120% zoom. Keep the dark tab strip, Interface, Instrument, Score, Automation, UDO and Comments hierarchy with Test on the right. Reuse the GPUI BSB layout and account for the properties dock.

## Decisions

Preserve existing contracts outside this scope. Keep host I/O and lifecycle in the host and preserve cancellation and failure diagnostics.

## Risks / Trade-offs

Edit code off — When a Machine is locked, private opcode edits are unavailable.

Same names — When two Machines have private definitions with the same name, an edit changes only the addressed collection.

Invalid operation — When the source placement changed or an edit failed, the project is unchanged.

## Constitution and license review

Original work in the existing GPL-3.0-or-later scope. No new runtime, build or packaging dependencies, helper operations, Node launches or assets. Existing notices apply.
