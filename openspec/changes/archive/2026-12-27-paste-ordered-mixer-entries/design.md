## Context

At 813d513f1 compare Electron `packages/blue-app/src/shared/project-editor/patch-document.ts` line 485 and `patch-mixer-bluelive.ts` line 920 for project-only payload checks and ordered insertion. `packages/blue-app/src/main/live-mixer-history.integration.test.ts` line 391 submits a mixed patch separately from Cut. `live-mixer-playback.integration.test.ts` line 2711 submits two effects through history. Neither demonstrates a multi-row renderer command. `renderer/components/workbench/panels/mixer/ChannelStrip.tsx` lines 403–565 captures one row. See the Phase 60 effect and independent Send contracts in project-editing.

## Goals and non-goals

One complete, reversible edit for an ordered chain segment. Preserve existing single transfers and authority boundaries. Leave the desktop gesture, worker admission, engine adoption and dependent edit recovery for follow-up checks.

## Decisions

1. Expose `MixerEdit::PasteChainEntries { channel, tap, after, entries }` and tagged `MixerEntryTransfer` variants Effect and Send. The JS edit type is `pasteChainEntries`. Each array member is `{type: 'effect', effect}` or `{type: 'send', send}`. Reuse the existing opaque transfer formats from `copyEffect` and `copySend` and generic submit path in `rust/js/index.mjs` and `rust/crates/blue-data-wasm/src/project.rs`. Reject empty input, positional members, extra fields, malformed transfer XML, unknown tags and private actions. Do not expose caller-assigned identities or arbitrary nested edits.
2. Resolve the current document, revision, channel, Pre/Post and optional stable anchor once. Append on absent or null anchor. Unlike Electron's clamped numeric insertion, reject a stale or foreign anchor to avoid silently changing the destination. Use existing transfer checks for document scope, channel provenance, effect data and depth, BSB writers, destination aliases and cycles, including bypassed and zero-level Sends. Transfers confer no execution grants or assignment authority. Keep effect curves intact and preserve the authored Send amount with automation disabled on the copy. Do not copy Score assignments.
3. Prepare all entries without changing the document. Reserve widget and binding IDs across the project and all copies. Every new Send edge has the same origin, so a cycle would require a pre-existing path back to that origin. Validate every destination against the complete current graph. Before allocating keys, project every insertion together in render order. Check existing and newly added writers, including calls through UDOs and Send-driven Subchannel order changes. Preserve existing effect wrapper and private opcode bindings in ordinary and closed-gate playback. A group containing only Sends that leaves Subchannel order unchanged introduces no writer or definition. Reserve all runtime entry and private opcode keys in one fallible identity allocation after validation. Cloned documents share an allocator, so speculative single submissions could consume keys on failure. Publish in input order with no fallible step after allocation.
4. Use one private inverse with ordered keys for detachment and retain removed payloads and opcode keys only for restoration. Check the entire inverse before mutation. Preserve the history state's authority and monotonic revisions. Account for retained storage. Classify the group once as a structural Mixer edit in `project/operation/live.rs`, preserving that classification across replay. This grants no new live capability. No asynchronous owner or cancellation step is introduced. Before submission, abandoning the transfers changes nothing.

## Verification and rollback

Compare ordered mixed chains, automation, XML reload and renderable CSD with live TypeScript on native, Node WASM and Chromium. Test invalid later members, exhaustion, stale operations, repeated copies, branching, savepoints and exact replay. Existing single commands remain independently usable. Reverting the added operation requires no project migration.

## UI scope

No visible change. No new selector, command, menu, layout or clipboard surface. The current occupied Score paste study verifies a separate single-row workflow.

## Constitution and license review

Original GPL-3.0-or-later changes within Rust and existing bindings. Electron supplies behavior only. Preserve the Blue data MIT notice and all asset terms. No new runtime, build or packaging dependency, Node requirement, production helper, native service, imported code or asset. No notice or inventory change expected. Preserve canonical XML, host isolation, execution permissions and the independent desktop build.
