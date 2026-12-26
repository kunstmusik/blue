## Context

At 9f10910f8, specs/103-global-undo-redo/spec.md FR-013 requires bounded oldest-action eviction and consent for history reset. packages/blue-app/src/main/project-history.ts uses 200 actions and 64 MiB with candidate checks. Rust retains one direction at a time. An empty field replaced by a long source creates a small undo record and a large redo record. The Phase 65.5 nested study in openspec/specs/rust-development/evidence.md measured 60,033,000 bytes for 1,000 effect edits.

## Goals / Non-Goals

Bound retained desktop history, preserve the linear authority of ProjectDocument and the savepoint token, and keep small edits compact. No snapshot history, persistent meter or changes to WASM/JS edit contracts. Temporary validation allocations, the active project, drafts and allocator overhead are outside the retained estimate.

## Decisions

Use the Electron defaults. At the measured rates, 200 nested effects retain about 12 MB. Large replacements need a separate ceiling even when action count is small. Keep committed action IDs independent of vector positions and retain the applied ID at the eviction floor. A branch clears redo only after successful validation. Use the existing saved token, selection, recovery and playback paths after publication.

On macOS arm64 a disposable single-threaded native probe used the existing CountingAllocator in rust/crates/blue-data/examples/effect_sharing.rs. Build the library with `cd rust && cargo build --locked -p blue-data` and compile the probe using `rustc +1.91.0 --edition 2024 -L dependency=target/debug/deps --extern blue_data=target/debug/libblue_data.rlib probe.rs`. Load rust/fixtures/sine.blue with label doc and prefix measure. Preallocate a Vec of UndoRecord with capacity equal to the count. Alternate a and b repeated N times via project_code_patch(GlobalScore, text) then submit ProjectOperation::ProjectCode, pushing each inverse. Subtract LIVE immediately after dropping that vector from LIVE just before drop, counting its backing allocation. The first inverse holds the original empty field. The existing cached native library measured 288 bytes inline, 320,992 bytes for 1,000 × 8-byte writes, 266,376 for 200 × 1,024-byte writes and 15,733,648 for 16 × 1,048,576-byte writes. This supports a 64 MiB cap in addition to 200 actions.

The desktop charges each step for the larger of undo and redo plus inline step, selection, editor and redo ticket storage. Preflight fixed-size gestures and small text swaps using the operation and a conservative limit on displaced data. Other operations prepare a detached candidate and measure the inverse returned by rehearsing undo on the original-capacity buffers. Replay staged edits on a compact private document so spare capacity from subsequent growth cannot enter an immutable restore payload. Recheck the resulting charge before publishing and reject unexpected overflow atomically. The document never publishes rehearsal revisions or selection. Allocation of opaque keys remains monotonic across detached attempts. None of these snapshots stay in history.

The portable private derive totals owned capacities and reachable values including Arc allocations and shared state tickets. A separate macOS arm64 Rust 1.91.0 debug measurement used a temporary copy of rust/crates/blue-data/examples/effect_sharing.rs, its prepare step with fixtures/mixer-insert-study.blue and examples/general/patternsLayerGroupExample.blue, and history_memory with 1,000 edits. Compare the before/after LIVE difference on dropping undo with the sum of UndoRecord::retained_bytes before drop. Actual and estimated bytes were 2,310,814 and 2,326,814 for study, 60,055,534 and 60,071,534 for nested and 4,700,891 and 4,716,891 for patterns. Shared state charging added 16 bytes per action.

The initial oversized request leaves all state intact and returns an explanation. ProjectEditor owns the decision and the existing draft snapshot. The user can cancel or explicitly permit one repeat within 30 seconds in the same project frame. Validate the same command kind and Save As destination, source history token and revision, label and limit. Bind permission to the typed operation including target and ordinal for serializable requests. IDs allocated while preparing new scenes can differ on retry. For compound text and private host operations match the proposed canonical XML instead. Validate XML before offering or consuming a reset. Never resume a stale synchronous call after a caller has abandoned a drag, staged file, close, quit or save. Repeat through normal validation, draft settlement, resource acquisition, save conflict checks and playback reconciliation. MCP writes cannot consume or open a reset prompt. Unattended starts reject pending fields before settlement.

A failed canonical XML check on save or current recovery publication guards subsequent eviction. While guarded, prepare privately and require a reopenable candidate before losing the earliest undoable state. This does not serialize every pointer edit or detect an unsaveable graph before the first save or recovery attempt.

## Risks / Trade-offs

Estimates may conservatively charge shared allocations repeatedly. Never publish a partial batch. An oversized edit has no recoverable inverse after a reset. Each oversized command requires a separate, explicit reset decision. Cancellation and unattended requests preserve the current project and both stacks.

## Electron UI reference

At 9f10910f8 packages/blue-app/src/main/project-history.ts provides an oversize explanation and a confirmation token. Use the existing native warning prompt with Cancel first, preserving platform typography, keyboard behavior and project focus. No usage strip or change to the Undo History list. See DESIGN.md and docs/typography.md. Matched macOS content captures are recorded in the project editing evidence. Native chrome and other platforms remain unverified.

## Constitution and license review

Reviewed Principles I, III, V and VI and the Rust/GPUI ownership map. Original Rust implementation under existing component licenses. The private GPL-3.0-or-later blue-retained-derive build crate uses existing locked proc-macro2, syn and quote dependencies under MIT OR Apache-2.0. No new host APIs, third-party assets, packaged helpers or Node requirements. Preserve portable ownership and native and WASM behavior.
