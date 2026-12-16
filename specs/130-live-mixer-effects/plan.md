# Implementation plan — Live mixer effects

**Feature** [Spec 130](spec.md) · **Branch** `codex/clip-launcher` · **Date** 2026-12-08

## Summary

Keep a single Csound performance and the existing running mixer. Give each editable effect a persistent processor, and let Blue publish a new processing order, bindings and transition phases together at a control-block boundary. Reuse the existing Mixer gestures and project history. Start with the reproduced ringing-echo/send reorder, then qualify true cold insertion, short fade on removal and bypass, and Undo/Redo through the shipping Score and Clips paths.

## Technical context

| Area | Decision |
| --- | --- |
| Runtime | Existing TypeScript packages and native C++ Blue Engine with stock, dynamically loaded Csound 7. No Csound fork, separate device or new third-party dependency. |
| Data and storage | Canonical `BlueData` and existing `.blue` XML. Detached, serializable mixer projection with stable editor-to-compiler identities. Main owns preparation. Native owns audible state, receipts and bounded DSP lifetimes. |
| Desktop targets | macOS, Windows and Linux. Test ordinary Score (classic whole CSD and qualified Runtime Score), standalone Clips and shared playback. Exercise both Render on Play and Always On according to their current eligibility and lifetime. |
| Test layers | Existing Vite+/Vitest tests, renderer/Mixer integration, client protocol, CMake/CTest, stock Csound matched-reference captures, then controlled physical-device trials. |
| Workload | Begin with the two-source, 48-kHz stereo fixture. Include mono Track panning, supported non-stereo project layouts, multi-strip changes, 48 stateful inserts, overlapping fades and repeated unique cold additions. |
| Cost | At 48 kHz and `ksmps=64`, allow at most two additional percentage points of one performing core on the 48-insert reference. On physical devices measure actual edits, callback p99/worst time and over/underruns at 512 frames and the smallest supported test buffer. Preserve the project's selected block size. |

## Constitution check

Design review against constitution 4.1.0 at the start of research and after the protocol, model and validation design. “Pass” below means the design respects the boundary. Product qualification is an implementation deliverable.

| Gate | Before research | After design and implementation evidence required |
| --- | --- | --- |
| Portable core | Pass | `@blue/data` generates plans and CSD from explicit inputs. Use static imports and host-neutral types. Main owns filesystem, library and process access. |
| Java and project compatibility | Pass | Java revision `3ca3f40579c48a023299a68130d8ab6b9e950974` preserves ordered `Effect`/`Send` entries under channel Pre/Post bins. Compare fresh Disk output before/after, including representative legacy and modern UDO styles. New realtime DSP lifetime is an intentional desktop extension. [Java Effect](https://github.com/kunstmusik/blue/blob/3ca3f40579c48a023299a68130d8ab6b9e950974/blue-core/src/main/java/blue/mixer/Effect.java) · [Java EffectsChain](https://github.com/kunstmusik/blue/blob/3ca3f40579c48a023299a68130d8ab6b9e950974/blue-core/src/main/java/blue/mixer/EffectsChain.java) |
| Serialization and migration | Pass | No new project or effect XML members. Existing validation, historical loading and save rules for project, standalone effect, library and BlueShare remain authoritative. No project or class migration. Verify clipboard/library copy, identity sidecars and saved-chain round trip. |
| State ownership and history | Pass | One main-process project, one `ProjectHistory` edit per accepted authoring gesture, one revision authority per live session. Library transfers, direct edits and Undo/Redo feed the same coordinator. Test pending, declined, stale, saved and restored cases. |
| Runtime isolation and lifecycle | Pass | Renderer uses existing typed project patches. Versioned engine client carries bounded mixer messages. Native performs each adoption, fades and reclaims and fences old sessions. [Revision contract](contracts/mixer-revision.md) · [Lifecycle review rules](../../docs/modularization.md#lifecycle-and-gesture-review) |
| Host paths | Pass | Main resolves plugin/media/fixture paths natively. Use the existing conversion only for filenames embedded in Csound text. Test paths with spaces and native Windows separators. Run shipping engine on Windows. |
| Verification | Pass | Reference is independently rendered stock Csound. Existing saved project controls and three deliberately wrong live transitions must remain discriminating. Test ordinary UI entry points, not only the engine API. |
| Correctness and speed | Pass | Put deterministic ordering, caps, parity, races and bounded resource-count tests in ordinary CI. Measure wall time on controlled reference devices only. Keep the raw configuration, measurements and inconclusive results. [Performance policy](../../docs/performance-testing.md) |
| Licensing and provenance | Pass | New core/client/native work is original MIT-scope Blue code. The data package includes separately attributed Apache-2.0 material. App, specs and original research fixtures use the repository GPL-3.0-or-later scope. Java is a behavioral reference. Use the existing public Csound 7 SDK boundary and runtime loading. No vendor code, new assets or binaries are copied. Recheck SDK notices if that boundary changes. [License map](../../LICENSING.md) · [Data notices](../../packages/blue-data/THIRD_PARTY_NOTICES.md) · [Native notices](../../native/blue-engine/THIRD_PARTY_NOTICES.md) · [Probe provenance](probes/README.md) |

## Project structure

| Location | Responsibility |
| --- | --- |
| `packages/blue-data/src/blue-data/{csd-mixer-codegen,csd-policy,csd-parameter-score}.ts` | Keep direct Disk generation. Produce interactive mixer sites, changeable operation order and stable dependency/control/automation manifests. Compiler copies receive identity sidecars. |
| `packages/blue-data/src/score/runtime-score.ts` and `packages/blue-data/src/mixer/` | Admit verified generated mixer plans independently of source scheduling. Preserve routing eligibility, ordered send taps, mono/stereo layout, non-stereo channel width and effective panner law. |
| `packages/blue-app/src/shared/project-editor/`, `packages/blue-app/src/main/project-history*.ts`, `unified-library/project-adapter.ts` under main | Recognize diff/identity through ordinary gestures, cross-chain moves, copies, library transfers and history replay. |
| `packages/blue-app/src/main/{main,engine-bridge,project-runtime-reconciliation,runtime-parameter-sync,secondary-editor-coordinator,clip-playback,shared-project-playback}.ts` | Negotiate capabilities at audio start, provide a single session-bound revision owner, route all adopted controls, defeat stale completions and keep actual failures scoped to the edit. |
| `packages/blue-engine-client/src/` and `native/blue-engine/src/{protocol,ipc,engine,csound}/` | Versioned command/receipt schema, generation checks, ordered publication, registered mixer control opcode and bounded ownership in the performing engine. |
| `native/blue-engine/tests/cpp/`, `packages/blue-app/src/main/`, `packages/blue-app/src/renderer/` | Native parity and lifecycle, cross-package playback/history, actual Mixer gestures and diagnostics. |
| `specs/130-live-mixer-effects/` | [Decisions and evidence](research.md), [state model](data-model.md), [engine contract](contracts/mixer-revision.md), [Mixer and history contract](contracts/mixer-history.md), [test guide](quickstart.md), [research probes](probes/README.md) and [implementation tasks](tasks.md). |

## Delivery sequence

1. **Prove the edit boundary.** Adopt one independently validated plan at a native k-cycle boundary and return its actual frame and sequence. Keep source and mixer signatures independent. Stage an empty editable chain at open as well as the existing chain. Ordinary Score's current Runtime Score qualifier excludes mixer effects and sends. Support the regular whole-CSD entry, and make the initial Runtime Score selection/dedicated program share the generated editable mixer or select an equivalently qualified full-orchestra path before first sound. Verify both under their own supported conditions, including the first live addition to a formerly empty running chain. A mid-performance engine switch cannot satisfy this requirement.
2. **Move first.** Keep ownership in an inline, mixer-wide pool keyed by stable identities. Use stock indexed `perf` at the author’s existing execution sites. Prove cross-send reorder and reversal without replacing the echo, then move it between chains/strips. Co-adopt layout and binding information for instruments already sounding. Keep untouched fixed processing on its existing path. Ensure ordinary user-editable bins are eligible without a new project flag.
3. **Cold addition.** Stage the effect and its transitive UDO/control/table/plugin dependencies away from the callback, with generation-private definitions and initial values. Demonstrate that failing or superseded preparation cannot leak changes into the active orchestra. Benchmark the remaining install step. If Csound's inline activation stalls or reinitializes the mixer, qualify a prebuilt/banked processing site or separate ordered stage within the same performance. The prior pre-mix prototype alone cannot justify mid-chain use. Capability advertisement requires successful repeated edits and reclamation on the supported Csound build.
4. **Bypass, remove and restore.** Crossfade between wet and dry over 10 ms at the old chain boundary. Disable pauses the installed processor and Enable resumes with the current controls. Remove releases the processor and Undo restores the authored entry with fresh state. Preserve processor state on moves and smooth the output at a layout or routing change. Test competing fades, retained Stop and Audio Off.
5. **Integrate history and qualify.** Reconcile from canonical committed state, including library adapters and Undo/Redo. Split the blanket “reopen project audio” path only for supported effect diffs. Keep compiler guards for unrelated edits. Track declined gestures separately so later independent moves can sound without activating a failed insert or a deferred send edit. The release gate includes offline parity, clean start from saved XML, physical edit trials and repeatable resource recovery. [Detailed tasks](tasks.md)

## Complexity tracking

The first technical risk is admitting previously unknown definitions into a stock performing instance without blocking it or affecting active global state before publication. The second is reclaiming object storage and compiled definitions on the older stock build. Both have explicit failure experiments and alternatives above. A preloaded menu of effects or a permanently shrinking free-slot count would leave Story 2 incomplete. The simpler direct generator remains the reference and the path for fixed workloads.

### Session revision transitions

Electron main owns the committed endpoint and the current engine bridge owns the
audible projection for one native instance. A session-local receipt never
changes the authored document or save checkpoint.

| Event | Next state and authority |
| --- | --- |
| Engine starts an interactive generated mixer | Negotiate alongside the existing playback handshake. The bridge holds the startup owner map and native generation. Playback without the negotiated facility keeps the ordinary Mixer. |
| History accepts a gesture | Capture the changed owners and anchors from the canonical endpoint. Submission runs independently of the history transaction and Save. Preserve the gesture as one audio operation. |
| Prepare becomes ready and the desired revision still matches | Publish the prepared request once against its fenced base. An applied receipt advances the audible order and its owner map. |
| A newer edit or Undo arrives during preparation | Cancel the old request. If an audio block already confirmed it, use that receipt as the base for the newer gesture. Recover ambiguous replies by inspecting the same request identity. |
| Native refuses an edit | Keep its authored state and explain the affected edit in the Mixer. The previous audible owners stay callable. Later gestures resolve against their actual audible anchors before publication. |
| Transport Stop in retained project audio | The same bridge owns the parked generation, including active tails. |
| Audio Off, normal audio teardown or document replacement | Invalidate requests and clear that session's Mixer status. Native owns disposal of the old generation. A stale completion has no authority in a replacement session. |
