# Implementation Plan: Dynamic Orchestra CRUD

**Branch** `codex/clip-launcher` · **Date** 2026-12-12 · **Target** Blue 3.0.0 · [Feature specification](spec.md)

## Summary

Separate authored instruments from definitions accepted by one running project. The composer edits normally and chooses **Apply to Audio** for source text. Blue automatically reconciles eligible structural changes and history transitions. Prepare private versions without disturbing active voices. Switch new note targets, routes and dependent schedule changes together, then confirm the first successfully rendered block. Preserve existing playback where live editing cannot be proved equivalent.

## Technical Context

| Area | Decision |
| --- | --- |
| Languages and dependencies | Strict TypeScript 5, React 19, Electron 44, C++17, CMake, existing ZeroMQ protocol v2 and stock double-precision Csound 7. No new dependency or engine fork. |
| Storage | Main-owned BlueData and existing project XML, library and history contracts. Runtime definitions, leases, receipts and audio endpoints live only in the session. |
| Platform | Packaged macOS arm64, Windows x64, Linux x64. Shared scheduled Score, Clips and both. Retain ordinary stock Score, Blue Live and older sidecar compatibility. |
| Tests | Workspace Vite+ and Vitest, browser interaction, typed IPC and codec fixtures, native CTest, clean single-CSD sample comparisons and opt-in packaged device trials. |
| Performance and scale | First eligible block after preparation, zero callback gaps or dropped buffers. Two sources, 48 inserts, 100 edits and reversals. Preserve existing budgets at both rates and lifetimes. See [measurement protocol](contracts/parity.md). |
| Constraints | One Csound instance, no recompilation of public targets in place. Fixed private voice boundaries and bounded storage. Csound parses the DSP within them. A refused live edit stays in the project. No rendering of drafts during an established performance. |

## Constitution Check

[Constitution 4.1.0](../../.specify/memory/constitution.md). Phase 0 entry review passed. These are design checks. Implementation must still supply the evidence.

| Gate | Before research |
| --- | --- |
| Portable data | PASS. Pure detached descriptions and CSD generation with strict static imports. Desktop, clock and file access stay outside data. |
| Java and compatibility | PASS. Retain Arrangement IDs, enabled state, bodies, legacy timing and normal exports. Live admission is the desktop extension. Verify Java behavior and existing golden output. |
| Migration | PASS. No XML, settings or library changes. Preserve resource validation, defaults, unsupported payloads and atomic import errors at each independent entry. |
| Ownership | PASS. Main owns BlueData and projects versions into one performance. Native audio confirms applied state. Windows consume typed snapshots. |
| History | PASS. Existing labeled document and Track patches own all durable edits. Test commit → undo → redo including references, dirty state and sound. Apply is transient. |
| Isolation | PASS. External Csound 7 through main and versioned engine client only. Keep Java helper and native guards intact. |
| Paths | PASS. Retain native filesystem paths and separate escaped Csound text. Cover Windows and Unicode imports and fixtures. |
| Verification | PASS. Require data, history, runtime, protocol, browser, compatibility and full rendered comparisons plus package builds and workspace checks. |
| Performance | PASS. Keep all functional cases in ordinary CI. Only controlled opt-in device measurements establish speed and continuity. |
| Licensing | PASS. Reviewed LICENSING.md, package metadata, licenses and notices. Original work in existing scopes only. App and repository docs GPL-3.0-or-later, Blue-authored data, client and native code MIT. Retain bundled Apache, MPL and Boost notices and manual-specific terms. No newly incorporated code, examples, dependencies or Java translations. Recheck file headers and provenance before implementation. |

## Project Structure

### Documentation (this feature)

[Research](research.md) records alternatives and source evidence. [Data model](data-model.md) defines transient identity and transitions. [Editor](contracts/editors.md), [engine](contracts/engine.md) and [parity](contracts/parity.md) contracts define the boundaries. [Quickstart](quickstart.md) owns acceptance and future evidence. [Tasks](tasks.md) orders the implementation.

### Source Code (repository root)

| Area | Integration |
| --- | --- |
| `packages/blue-data/src/` | Add `blue-data/live-orchestra-plan.ts` for immutable descriptors, eligibility and fixed dependencies. Integrate with `arrangement.ts`, `blue-data/csd-policy.ts`, `blue-data/csd-mixer-codegen.ts`, `score/runtime-score.ts`, targeting and Clips generation. Extend the independent `blue-data/shared-playback-reference.ts`. Keep ordinary rendering unchanged. |
| `packages/blue-engine-client/src/` | Add typed `orchestra-revision-protocol.ts`, negotiated capability, client operations, bounded readers and cross-language test vectors. |
| `native/blue-engine/src/` | Add protocol codec, `engine/OrchestraRevisionPublication` and `csound/StockOrchestraRevision` beside the mixer facilities. Integrate CsoundEngine, RuntimeScoreSession, shared boundary, host activation records and ZmqHandler. |
| `packages/blue-app/src/main/` | Separate `live-orchestra-reconciliation.ts` from playback orchestration. ProjectHistory supplies accepted document transitions. Main prepares detached candidates, owns cancellation and diagnostics and projects only confirmed state to all window types. |
| `packages/blue-app/src/shared/`, `preload/`, `renderer/` | Project-only typed Apply/status, registered IPC, editor-wide action for the selected instrument, shortcut tooltip and failure notification, Arrangement and Track controls. Preserve global activity flags, Library and Blue Live behavior. |

## Delivery and decisions

1. **Prove admission first.** Use disposable fixtures to reproduce early public replacement, private p1 leakage and late source processing. Prove the bounded numeric approach under collision, concurrent version and precision tests. Require exact startup, overlap and retirement comparisons. Gate enablement on evidence. A refusal of every example cannot satisfy a story.
2. **US1 vertical slice.** Hold a finite note across an explicit body change, preserve a live delay, handle latest-intent and failed attempts and restore sound on Undo. Include a Track-containing project with no Clips active. Allow fixed voices to keep using the shared scheduler, including projects with no replaceable voices. Independently test Csound compilation errors, stereo routing, the unchanged startup program, and release tails. Preserve ordinary playback when scheduling itself is incompatible.
3. **US2 and US3.** Integrate true cold introduction, default strip capacity, full structural transactions, independent identities, renumbering, withdrawal and stable retirement. Keep ID validation atomic. Revalidate pending grouped launches and future attacks before switching.
4. **US4.** Preserve before-override targeting through generation. Reuse the same version and routing rules for embedded instruments in both window types. Trigger at the next eligible onset independently of the loop-content revision.
5. **Qualification.** Use a controlled test launch switch to exercise the candidate in automation and packaged qualification builds. Enable negotiated existing-body edits by default during development. Retain the opt-in switch for packaged builds until the eligible subset passes ordinary regressions and corresponding physical evidence. Treat inability to preserve exact ordering, bounded compiler behavior or deadline continuity as a failed qualification. Document restricted configurations. Recording and general graph rewrites remain separate.

## Constitution Check after design

PASS for all ten entry checks. The [editor contract](contracts/editors.md) explicitly separates Apply from project history and covers rollback, pruning and detached senders. [Engine admission](contracts/engine.md) leaves unsupported layouts, loaders, normal disk generation and existing communications intact. No persistent ID or resource migration. Preserve native path semantics, existing package notices and GFDL manual attribution. [Quickstart](quickstart.md) separates deterministic coverage from opt-in physical trials. The existing metering soak is a separate timing concern, with no threshold adjustment or new mixed suite. No exception requested. These decisions do not certify implementation or device performance.
