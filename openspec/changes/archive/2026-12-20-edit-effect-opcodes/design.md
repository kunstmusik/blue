# Phase 80 — Effect-owned UDOs

## Context

Keep one isolated candidate document for the whole effect, including UDOs. A shared name, channel or index cannot identify an effect instance. Preserve other mixer entries, BSB parameter links, bypass and routing.

## Electron UI reference

Compared `packages/blue-app/src/renderer/components/effect-editor/EffectEditorPanel.tsx`, use-udo-callbacks and UdoWorkspacePanel at `88b0f9f0d` to running Electron 3.0.0-beta.7 captures on dark macOS 2×. Open Edit Effect Definition on each Master Gain in rust/fixtures/mixer-insert-study.blue. At 1200×768 100% and 900×650 120%, the centered dialog spans 88% width and 82% height. Effect ports and Style stay above Interface, Code, UDO and Comments. The selected UDO has its own Style and Test Opcode, table, adjustable split and code tabs. Retain Cancel and OK and keep the constrained view scrollable. Import follows in Phase 81.

## Decisions

The dialog owns the local editor, staged list operations, selection and pending buffers. Settle locally on row changes and before OK. Preserve text on rejection, composition or competing edits. Cancel and stale callbacks cannot publish. Validate a whole effect batch against its entry and originating revision before a single history edit. Guard references in the candidate, preserve keys across reorder and test same-name pre and post instances on native and WASM against TypeScript. Confirm actual gain offline.

## Risks / Trade-offs

A pending UDO, effect body and interface can change together. Avoid treating a local operation as project Apply or allowing the underlying project editor to handle modal keys. No live patching.

## Constitution and license review

Original GPL-3.0-or-later Rust and GPUI work. Existing Electron and @blue/data behavior references and existing Blue fixtures. No new dependencies, assets or notice obligations.
