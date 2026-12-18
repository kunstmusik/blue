# Implementation Plan: Dynamic mixer routing

**Branch** `codex/clip-launcher` · **Date** 2026-12-12 · **Target** Blue 3.0.0 · [Spec 132](spec.md)

## Summary

Make the Room reverb workflow audible in one continuously running Csound session. Prepare a complete valid routing change, publish it at a block boundary with its affected inserts and controls, and expose the result after confirmation. Keep ordinary Disk Render and independent replay separate. Preserve shared Score and Clips scheduling, instrument versions and effect state.

## Technical Context

- **Application** Strict TypeScript 5 in the pnpm workspace, Electron 44 main and preload, React 19 renderer, portable data core, protocol v2 engine client over ZeroMQ, C++17 sidecar built with CMake and stock double-precision Csound 7. No new runtime dependency.
- **Storage** Existing BlueData mixer, project history and serialized project. Per-session routing, snapshots and processor memory are disposable. Verification traces live only in external test output.
- **Platforms and testing** macOS arm64, Windows x64, Linux x64. Vite+ unit and browser tests, CTest, native integration, packaged Electron, independent stock renders and controlled audio capture.
- **Scale** Use negotiated finite storage. Exercise 100 edits and reversals, two live sources, 48 inserts, nested returns, control automation and overlapping edit fades. Preserve SC-004 and its matched baseline.
- **Execution** Bounded return schedule with stable strip storage, one confirmed revision and sample-linear output smoothing. Independent stock CSD replay reconstructs the complete performed mix.

## Constitution Check

[Constitution 4.1.0](https://github.com/kunstmusik/blue/blob/d2a584660bd9a3ea29c8c7c378de57ed55527d1c/.specify/memory/constitution.md). Entry review before research.

| Gate | Entry assessment |
| --- | --- |
| I. Portable data | PASS. Strict static imports and deterministic data transforms. No host, dynamic import, DOM or device work in data. |
| II. Java and compatibility | PASS. Compare Java Mixer and existing saved renders. Preserve existing validation, defaults, independent resources, disabled mixer, unsupported content and atomic diagnostics. Hearing edits during playback is the intended desktop extension. |
| Migration | PASS. No structural, class-local, settings or Library format change. No new XML or persistent identities. |
| III. Ownership | PASS. Main owns authored BlueData. Session owns accepted routing. Typed snapshots inform windows. No renderer model writes. |
| History | PASS. Use labeled document patches for every Mixer gesture. Test commit → undo → redo, previews, references, dirty state and audible reconciliation. |
| IV. Isolation | PASS. Main owns filesystem, helpers and engine connection through the versioned client. Keep Csound and transport out of renderer and data. |
| Paths | PASS. Native host paths, separate escaped forward-slash Csound text, portable fixtures, Unicode and Windows checks. |
| V. Evidence | PASS. Require regression, compatibility, contract, UI, parity and staged playback checks plus workspace builds and lint. |
| Measurement | PASS. Retain correctness workloads in ordinary CI. Only opt-in controlled runs can qualify callback continuity or CPU. |
| VI. Licensing | PASS. [Licensing map](../../LICENSING.md), package metadata and notices reviewed. Original changes only within GPL-3.0-or-later app and repository docs and MIT Blue data, client and native scopes. Preserve manual terms, bundled Apache, MPL and Boost notices and external Csound license. No Java translation, new third-party code or assets. Recheck destination headers before implementation. |

## Project Structure

### Documentation

[Requirements](spec.md) · [Review](checklists/requirements.md) · [Research](research.md) · [Data model](data-model.md) · [Editing](contracts/editing.md) · [Native protocol](contracts/engine.md) · [Parity](contracts/parity.md) · [Validation](quickstart.md) · [Tasks](tasks.md)

### Source code

Use the existing workspace. Paths are relative to the repository root.

| Area | Responsibilities |
| --- | --- |
| `packages/blue-data/src/mixer/` | Pure proposal validation, detached routes, ordering and control ownership alongside mute/solo policy and existing live mixer plans. |
| `packages/blue-data/src/blue-data/` | Startup manifest, generated routing, independent performed reference and fixtures. Keep direct disk code unchanged. |
| `packages/blue-engine-client/src/` and `native/blue-engine/src/protocol/` | Negotiation, bounded codecs and request outcomes. Preserve legacy bytes. |
| `native/blue-engine/src/engine/`, `src/csound/` and `src/ipc/` under that component | Prepare, dispatch, claim at the audio boundary, acknowledge, inspect and reclaim. |
| `packages/blue-app/src/shared/`, `src/main/` and `src/preload/` under that package | Typed Mixer actions, isolated history candidate, single reconciliation owner, playback integration, controls, automation, meters and pending feedback. |
| `packages/blue-app/src/renderer/` | Existing Mixer controls and portals in both hosts. Bind by confirmed ownership and retire stale previews. |

Follow the [boundary and lifecycle review](../../docs/modularization.md#lifecycle-and-gesture-review). Keep new graph validation, route codecs, schedule compilation and performed reference in focused modules. Existing large files delegate at their current boundaries. Do not build a second history store, engine, command queue or renderer-side routing authority.

## Phase 0 · Decisions and proof obligations

[Research](research.md) resolves routing order, stable identity, eligibility, history, retirement and independent render strategy. Before feature integration, save baseline render and history fixtures. Reproduce pending routing, check actual Csound qualification and probe two returns with reversed dependency order, existing named inputs, independent meter histories and unchanged DSP under a block switch. Require a stock comparison and bounded storage. A failed probe blocks that configuration. Preserve the old path.

## Phase 1 · Design and delivery

The [model](data-model.md) defines owners and transitions. [Editing](contracts/editing.md) governs valid changes and recovery. [Engine](contracts/engine.md) defines the wire format and processing order. [Parity](contracts/parity.md) defines independent reconstruction. Deliver four testable increments after shared setup.

1. **Room, P1.** Start with no spare authored returns. Activate bounded return storage, insert a compatible effect, add two destination-first Post Sends, bind levels, meters and gates and reverse the workflow with history. Include coincident compatible Apply, loop and handoff. Limit the first demonstration to source → return → Master. Preserve unsupported combinations as pending.
2. **Taps and outputs, P1.** Support existing and new Sends across Pre/Post, cross-strip moves, independent copy, retarget, bypass, automation and direct outputs. Exercise keyboard and pointer paths. Confirm stale writes cannot land on another owner.
3. **Nested routes, P2.** Admit all in-capacity acyclic return dependencies regardless of display order. Enforce deterministic traversal and exact sums. Hard rejection protects invalid edits. A valid over-capacity change is recoverable without resetting audio.
4. **Return lifecycle, P2.** Complete populated bus rename and deletion, reference repair, protected named writers, 10 ms output transitions, fresh Undo and safe reuse. Test simultaneous routing and effect removal, including rapid Undo.

Each increment has lower-boundary tests, an independently runnable project, audible Undo/Redo and full reference comparisons. Use the negotiated path for supported sessions in development and packaged builds. Verify fallback when the capability is absent or the project cannot use the routing path.

## Constitution Check after design

| Gate | Design assessment |
| --- | --- |
| I. Portable data | PASS. Pure topology and separate stock timeline emitters. No runtime connection or dynamic dependencies in data. |
| II. Compatibility and migration | PASS. [Java reference and history](research.md#saved-behavior-and-ordering) and current saved arithmetic remain the baseline. The extension is live adoption. Validate new edits without tightening XML loading. Keep legacy aliases, missing-field defaults, unexpected-member errors, retained payloads and atomic failure at project, standalone, Library and BlueShare roots. No migration. |
| III. Ownership and history | PASS. [Editing contract](contracts/editing.md) maps add, move, copy, output, amount, rename and removal to typed named commits. Detached proposals, intact before/after identities and independent preview cancellation prevent partial changes. Main controls session and history, native confirms sound. |
| IV. Isolation and paths | PASS. Existing main-owned client and versioned native messages. No new service or permission. Native paths for host APIs, explicit conversion when embedding Csound paths. Verify clean relocated references, Unicode and Windows. |
| V. Verification | PASS. [Quickstart](quickstart.md) defines functional, failure, rendering, native, desktop and compatibility checks. CI exercises Orchestra on stock double Csound 7.0. Verify capability fallback separately. |
| Performance | PASS. [Measurement protocol](contracts/parity.md#controlled-measurements) fixes callback and CPU boundaries, 48-insert workload, reference profiles, warmup, alternating pairs, budgets and retained evidence. Keep existing MeteringBenchmarkSoak failure visible. No timing claims from ordinary CI. |
| VI. Licensing | PASS. Original implementations stay in the existing scopes. CI must verify binary provenance, hashes and runtime licenses for any separate qualification toolchain. No copied source, new bundled fixture, package or runtime redistribution is planned. Reference Java behavior only. |

No constitutional exceptions. Record the physical device qualification results separately for each packaged profile.

## Review follow-up

New Send amounts and return fader and pan lanes use the existing native
automation evaluator. Negotiate `live-mixer-route-automation-v1` separately.
The main process stages curves for a new slot and incarnation before publication.
Only the adopted plan resolves those names. A cancelled preparation or removed
owner releases its bindings. Existing compiled lanes retain their channels.
Keep unsupported lanes pending on older peers. Use native meter storage for
reserved returns and publish only active meter identities. Open a new or re-enabled Send with the existing 5 ms gate ramp in both
live playback and independent disk reconstruction. Reserve the Master
correction for discontinuous changes such as removal.

The dialog owns its drag until commit, loss of capture, external replacement,
cancellation or unmount. The renderer subscribes to clip state changes without
rerendering the strip on every frame. These changes use original code in the
existing component license scopes and introduce no persistence or dependencies.
