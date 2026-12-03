# Implementation Plan: Runtime Score Scheduling

**Branch**: `codex/clip-launcher` | **Date**: 2026-12-02 | **Spec**: [Runtime Score Scheduling](spec.md)

**Input**: [Feature specification](spec.md)

## Summary

Add a capability-gated Score playback mode that schedules prepared events and automation on one native project transport, adopts committed edits at audio control-block boundaries, and can release the exact activation owned by an edited source. Preserve established whole-CSD playback and offline rendering. The first supported path covers qualified finite numeric notes, with session-only identities and no new project schema. Future Clips playback can use the clock and source ownership contracts. Clips authoring, scene policy and Track takeover are separate features.

Native per-activation control depends on an additive Csound host extension. Establish that capability with real audio-engine tests before enabling live application in Blue. The external extension may be developed in parallel with portable compilation and a mock native scheduler. An unextended or unqualified host continues using whole-CSD playback.

## Technical Context

**Language/Version**: Strict TypeScript using the workspace toolchain, C++17 native engine, versioned C-compatible optional Csound host API

**Primary Dependencies**: Workspace-local Vite+, Electron main, the existing `@blue/data` generation pipeline, `@blue/engine-client` and its ZeroMQ transport, the existing native dynamic Csound 7 loader, and a qualified tracked-event extension

**Storage**: Existing `.blue` and resource formats. Detached compilation, prepared revisions, source/trigger/activation identities and status are session data

**Testing**: Vite+ package tests, deterministic fixture and fake-host native tests, real-Csound integration and targeted regression checks for Score playback, document history and Blue Live

**Target Platform**: Existing macOS, Windows and Linux desktop targets. Enable the new path only where the specific extension version and runtime configuration have passed qualification

**Project Type**: Desktop app with a browser-safe data package and isolated native audio sidecar

**Performance Goals**: Dispatch admitted events within one documented scheduling quantum, with no accumulating phase error across 100 or more loop passes. Retain bounded dispatch and adoption work and measure native-stage cost and edit-to-audio separately

**Constraints**: Preserve observable Score/CSD semantics for admitted forms, authored p-fields and independent source ownership. Keep compilation, transport IPC and snapshot reclamation off the performance thread. Use atomic applied revisions and a compatible fallback when readiness fails

**Scale/Scope**: One project transport per playback session, finite note and eligible automation work, and bounded prepared command/event/lifecycle tables with admission limits. Initial numeric coverage is intentionally narrow. Named/string, file-backed, held/tied and other forms require explicit qualification or use existing playback

## Constitution Check

*Gate reviewed before planning and rechecked against the Phase 1 artifacts.*

- **Portable data core — PASS.** Original, host-neutral compilation and derived data live in `@blue/data`, with static top-level imports. Main owns host runtime resolution and scheduling publication.
- **Java and project compatibility — PASS.** Keep static CSD generation, rendering and project/resource acceptance on their established paths. Check tempo curves, root/layer/Track processing boundaries and existing CSD fixtures against the Java behavioral reference in [research](research.md#evidence-and-provenance). Explicit runtime divergences are limited to the qualified playback form, onset-only seek for generic notes, and documented reinitialization and release behavior. Whole-CSD fallback is required for timing-sensitive or otherwise unqualified code.
- **Migration scope and ordering — N/A.** No new XML, loader/writer behavior or resource roots. Disk, library and BlueShare inputs continue to use their existing loaders. Runtime rejection carries no serialization consequence.
- **Canonical ownership and contracts — PASS.** Electron main owns BlueData, history and the requested publication baseline. Blue Engine owns the applied revision, project transport and trigger associations. Csound owns exact activation lifetimes. A typed engine contract publishes lifecycle telemetry; the renderer consumes a serializable status projection. [Data model](data-model.md) · [Engine contract](contracts/engine-runtime.md)
- **Project history and undo/redo — PASS.** Subscribe to canonical publication/restore from existing history, including structural writes. Existing semantic labels and dirty-state behavior apply. No new project writer or live preview history path. Test commit→undo→redo and audible reconciliation, including a failed or superseded intermediate revision.
- **Runtime and engine isolation — PASS.** Main owns filesystem, process, Java and ZeroMQ access. Only the native sidecar loads Csound and manages its lifetime. Keep Blue Live's engine path independent. [Lifecycle contract](contracts/playback-lifecycle.md)
- **Host-path portability — PASS.** Reuse existing path/asset resolution and embedded Csound text escaping. Initial typed numeric event dispatch introduces no filesystem encoding or paths. Future file-backed qualification requires source-offset/Windows path cases and preserves native host paths.
- **Verification evidence — PASS at design review.** The quickstart maps the functional scenarios to portable, main, native and real-Csound checks. A prototype and supported-host evidence are implementation gates. [Quickstart](quickstart.md)
- **Correctness/performance separation — PASS.** Deterministic timing, voice ownership, lifecycle and recovery cases stay in ordinary correctness suites. Run speed measurements through existing opt-in commands on controlled reference machines and record settings, measurements and inconclusive outcomes. [Performance testing guide](../../docs/performance-testing.md) · [Quickstart](quickstart.md#controlled-performance-validation)
- **License compatibility and provenance — PASS for the planned boundary.** Write original Blue integration within GPL app/docs and MIT data/client/native scopes. Java and Csound sources supply behavioral evidence only. Any Csound implementation stays in its upstream LGPL scope and uses the additive public ABI boundary. This plan adds no bundled Csound binary or dependency. Before any different distribution model is adopted, resolve licensing, source, notice and packaging obligations. [Scope map](../../LICENSING.md) · [Research provenance](research.md#evidence-and-provenance)

The Csound work is based on upstream `891a1d2bbce5a3e4701d89bc4420282fea709bcc`. Csound's `COPYING` contains LGPL 2.1, and the public header and modified engine source headers apply LGPL 2.1-or-later. Keep the tracking implementation, tests and old-header probes in the Csound checkout with those terms. Blue's MIT native engine uses an original compatibility declaration for the seven C symbols and the local loader. Its existing libzmq/MPL-2.0 and Boost/BSL-1.0 notices still apply. Blue packages do not include the candidate library, its sources or probe binaries. Preserve the upstream notices and corresponding-source obligations if the candidate library is ever distributed. [Upstream Csound source](https://github.com/csound/csound/tree/891a1d2bbce5a3e4701d89bc4420282fea709bcc) · [Native third-party notices](../../native/blue-engine/THIRD_PARTY_NOTICES.md)

## Project Structure

### Documentation

```text
specs/124-runtime-score-scheduling/
├── spec.md
├── checklists/requirements.md
├── plan.md
├── research.md
├── data-model.md
├── contracts/
│   ├── csound-tracked-host.md
│   ├── engine-runtime.md
│   └── playback-lifecycle.md
└── quickstart.md
```

### Source code

```text
packages/blue-data/src/{score,sound-objects,time,blue-data}/
packages/blue-engine-client/src/
packages/blue-app/src/{main,shared,preload,renderer}/
native/blue-engine/{src,tests}/
```

**Structure Decision**: Extend existing generation at the reusable data seam, history-based publication in main, binary capability negotiation in client/sidecar, and the native performance loop. Use the existing Score transport controls and status surface. Keep any Csound-side implementation in the Csound workstream.

## Implementation sequence

| Stage | Deliverable and exit condition |
| --- | --- |
| **1. Prove tracked Csound control** | Negotiate the full host extension on the supported numeric ABI. Use actual Csound to prove admission versus activation, exact release of the middle of three same-target finite voices, tail completion, slot reuse, epoch invalidation and bounded result retention. Verify old hosts/plugins and partial/unextended capability fallback. No new runtime path is enabled until this gate passes. |
| **2. Prepare portable Score revisions** | Reuse existing generation and timing semantics. Create detached typed finite-event output, provenance-aware logical keys and a dependency classification. Compare eligible output to static generation. Start with whole supported Score generation and scoped voice reconciliation. Introduce smaller compilation scopes only when dependencies permit and measurements justify them. |
| **3. Integrate native scheduling and protocol** | Add validated, opt-in session and revision operations. Implement project-time mapping, block-boundary adoption, loop and finite completion, generation fencing and exact voice reconciliation. At wrap, release outgoing Score activations before incoming onsets and let their tails finish. Validate first with a fake host, then on real Csound. Changes in project state become visible only after applied acknowledgment. |
| **4. Integrate Score and compatibility fallback** | Publish from history and structural reconciliation paths, coordinate Score and automation through one applied revision, expose actionable status through the existing bridge, and exercise commit→undo→redo, seek/stop, stale work and failed publication. Send Audio-only mute/solo edits through live mixer gates. Apply changes to event eligibility through the Score revision, together with any gates changed by the same edit. Use established playback for ineligible startup and an explicit restart for changes requiring dependency rebuild. Verify Blue Live and static/offline regressions. |
| **5. Qualify supported configurations** | Record the exact Csound revisions and host/capability matrix, deterministic correctness and opt-in performance evidence. Initial coverage includes finite numeric notes and only the generation forms and runtime configurations supported by the evidence. Adding a new form requires parity, timing and lifecycle qualification. |

Stages 1 and 2 are independent until native integration. Phase 1 records semantic contracts and defers binary field allocation and C ABI signatures to the implementation workstreams. [Tracked host contract](contracts/csound-tracked-host.md) · [Native protocol contract](contracts/engine-runtime.md)
