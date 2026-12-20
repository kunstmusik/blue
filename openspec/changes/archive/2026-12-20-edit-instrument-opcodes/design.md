# Phase 79 — Instrument-owned UDOs

## Context

Preserve one authoritative document. Reuse validated declaration commands and formatting. Keep document, revision, stable assignment and local definition identity independent of name and displayed number. Assign independent keys on instrument copies. Test replay across structural changes and preserve BSB parameters, aliases and unedited local lists. Use the arrangement operation boundary and distinguish an accepted edit from a failed selection or pending editor.

## Electron UI reference

Read `packages/blue-app/src/renderer/components/workbench/panels/orchestra/EmbeddedUdoPanel.tsx`, GenericInstrumentEditor, BlueSynthBuilderEditor and UdoWorkspacePanel at `0564f3962`. The captured running Electron 3.0.0-beta.7 view of `examples/pieces/stevenYi/05_reminiscences/reminiscences.blue` on dark macOS at 2×, 1200×768 at 100% and 900×650 at 120% shows Guitar 6 with declick and Reson 6 - Orch 3 with yiEnvelope. The blue underline marks UDO beside Instrument for Generic or after Interface and Code for BSB. The 41 pixel Add and Import row precedes four columns, the adjustable divider, signature fields and Code and Comments. Reuse Phase 78 sizing and controls with a constrained scroll fallback. File and library commands follow separately.

## Decisions

The owner panel retains buffer identity, composition state and split size. Workbench coordinates drafts, frame commands, history, persistence and playback. A stale or rejected request cannot retarget an assignment or lose the previous text. Protect competing drafts on selection changes, save and undo. Only publish through one typed operation. Validate submitted edits on native Rust and WASM against live TypeScript.

## Risks / Trade-offs

A project definition and a local definition can have the same name and different bodies. Test generated aliasing and the actual audio of an edited caller separately. No new performance or script execution authority.

## Constitution and license review

Original GPL-3.0-or-later work within existing Rust and GPUI components. Electron and MIT data model supply behavior. Keep original example and notices in place. No additional dependencies or copied assets.
