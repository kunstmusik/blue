# Implementation Plan: Shared Machine playback and ScoreObject audition

**Branch** `codex/134-shared-machine-playback` · **Date** 2026-12-16 · **Spec** [134](spec.md)

**Input** [Feature specification](spec.md) · **Baseline** `develop` at `966fc6306`

## Summary

Keep one Project Audio owner. Prepare a selected-only timeline beside the project and exchange sequenced playback at one audio block boundary. Keep independent input, mixer and tails alive. Extend existing Machine generation to produce ordinary events and, for surviving self notes, private per-occurrence resources. Bind accepted sounds to attacks through release. Reuse the same preparation for Blue Live and Clips with their own clocks and ownership.

## Technical Context

| Area | Decision |
| --- | --- |
| Language and dependencies | Strict TypeScript 5, React 19, Electron 44, existing Vite+, Node 22, pnpm 12.8.1, Java 17 helper, C++17, CMake 3.21+, ZeroMQ and stock double Csound 7. No new dependency. |
| Storage | Existing BlueData and XML, local lifetime preference and existing prepared-media cache. Derived snapshots, bindings and receipts are disposable. |
| Testing | Vite+ unit and browser tests, Chromium, native CTest and release sidecar integrations, ordinary CSD comparisons and controlled desktop listening. |
| Platform | Desktop macOS arm64, Windows x64, Linux x64. Main and detached workbench windows share one document and output owner. |
| Performance | Preserve existing audio budgets. Publish bounded prepared work without waiting, compiling, allocating or reading files on the callback. No new elapsed-time threshold. |
| Scope and limits | One sounding sequenced timeline and one replacement candidate per session, concurrent independent inputs and retiring voices. Respect negotiated limits including existing 4 MiB Score payload and 8,192 event ceilings. Reject excess before takeover. |

## Constitution Check

Initial review against [constitution 4.1.0](https://github.com/kunstmusik/blue/blob/d2a584660bd9a3ea29c8c7c378de57ed55527d1c/.specify/memory/constitution.md) before design and research. Each gate below passes for the proposed scope.

| Gate | Initial decision and evidence required |
| --- | --- |
| Portable data core | PASS. Pure transformations, top-level static imports and host-supplied generation interfaces only. No Electron, Node, DOM, dynamic imports or inline import types in data. Document public types and run the API build. |
| Java and project compatibility | PASS. Compare Java `3ca3f405` Sound, ObjectBuilder, Instance and audition with existing [Machine XML](../119-machine-consolidation/contracts/machine-xml.md) and [generation](../119-machine-consolidation/contracts/generation.md). Preserve ordinary CSD and inactive payloads. Keeping audio through preview preparation is the requested divergence. |
| Migration scope | PASS. No schema changes. US5 widens only the Live placement check for valid Audio and Both Machines, including imported Sound. Keep raw project migration ahead of binding and shared concrete resource conversion at project, standalone disk, library and BlueShare ingress. Test legacy defaults, conflicting fields, warnings, atomic rejection and canonical reload. |
| Ownership and contracts | PASS. Main owns BlueData, project history and Project Audio. Renderer owns interaction only. Validate typed preload messages and versioned client contracts against current session. Native owns actual adoption and retirement. Preserve the failed-release gate. |
| Undo and redo | PASS. Existing typed document actions and semantic labels for add, move, remove, mode, template, source, control and preset edits. Verify commit → undo → redo with linked references, identity, dirty state, audible behavior and cancelled gestures. No new durable writer for Apply or preview. |
| Runtime isolation | PASS. Main owns execution permissions, Java, processes, device, filesystem and engine client. The renderer receives bounded status. External runtime failure is explicit. |
| Paths | PASS. Keep native paths for host APIs, existing platform identity helpers for comparisons and escaped forward slashes only at Csound text emission. Test Windows native and synthetic paths, quotes, Unicode and injected access failures. |
| Verification | PASS. Gate by story with deterministic contracts, lifecycle races, parity, browser, native and desktop scenarios in [quickstart](quickstart.md). Include negative and legacy-peer cases and workspace lint, types and builds. |
| Correctness and performance | PASS. Keep full functional workloads including resource limits in ordinary CI. Use [performance testing](../../docs/performance-testing.md) and [desktop qualification](../../docs/desktop-audio-qualification.md) separately. No mixed timing tests added or legacy timing gates moved. |
| Licensing | PASS. Reviewed [licensing](../../LICENSING.md), component metadata and notices. Original work in GPL-3.0-or-later app/docs and MIT data, client and native scopes. Existing Apache-2.0 data tables, linked MPL/Boost dependencies, external Csound and separate EPL Java helper remain unchanged. Behavioral comparison only. No translated code, imported assets, dependency or distribution changes. Recheck headers before coding. |

### Post-design review

PASS for I–VI at design level. The [data model](data-model.md) separates saved ownership from temporary resources. The [desktop](contracts/desktop.md), [generation](contracts/generation.md) and [engine](contracts/engine.md) contracts require typed validation, same-device adoption, bounded cleanup and negative tests. The Live placement relaxation is evidenced in [research](research.md). It does not expand the Machine grammar. Old peers keep their original commands. No new infrastructure, policy exception or release claim. Block the affected capability if the stock engine cannot prove safe staging, release or clock isolation.

## Project Structure

### Documentation (this feature)

`specs/134-shared-machine-playback/` contains this plan, [spec](spec.md), [checklist](checklists/requirements.md), [research](research.md), [data model](data-model.md), the three contracts above, [quickstart](quickstart.md) and the subsequent task breakdown.

### Source Code (repository root)

| Owner | Existing seams and planned additions |
| --- | --- |
| `packages/blue-data/src/` | `score/audition-project.ts`, `score/runtime-score.ts`, `score/runtime-score-provenance.ts`, `blue-data/csd-policy.ts` and `sound-objects/`. Extract selection timing and Machine events at generation. Extend `live/` and `clips/` separately. |
| `packages/blue-app/src/` | Keep `main/main.ts` as wiring. Add shared audition and Machine reconciliation owners beside `main/shared-project-playback.ts`. Use `shared/` and `preload/` contracts, renderer stores, menu and Machine editor. |
| `packages/blue-engine-client/src/` | Capability constants, additive codecs and EngineClient calls. Pair tests with native wire fixtures. |
| `native/blue-engine/src/` | `protocol/` decoding, `engine/` prepared transactions and shared scheduling, `csound/` private definitions and exact activation leases. Test via `native/blue-engine/tests/`. |

**Structure decision**. Apply the [lifecycle review](../../docs/modularization.md#lifecycle-and-gesture-review) to each new owner. Keep musical preparation portable, reuse project and Live services and keep Csound resources in native code. No parallel project model or additional audio owner.

## Delivery sequence

1. **US1**. Prove atomic takeover with existing material, isolated timing and continuous input. Keep pending preparation independent from the renderer's current transport. Ship this slice first.
2. **US2**. Extend shared Score preparation for note-generating Machines in either startup order, preserving placement identity and execution rules.
3. **US3**. Prove staged private definitions and local automation before enabling Audio and Both in Score and audition. Include overlapping releases and failed preparation.
4. **US4**. Wire live controls, preset batches, explicit Apply and history to the installed occurrences. Show audible versus pending state.
5. **US5**. Add distinct Live trigger and Clip cycle integrations. Change Live placement checks consistently across load, edit, replace and trigger. Validate all paths before advertising support.

## Complexity Tracking

No constitution violations. Separate prepared and sounding state is required to leave current music intact on rejection. A second host would violate device ownership.

## Machine table support

Extend the portable private definition builder with an owner-indexed table inventory. Expand fixed widgets on the detached model before binding occurrence controls. Use the existing Java Arrangement convention of matching Global Orchestra and instrument substitutions for one assignment. A shared Machine uses a private namespace because it has no public assignment number. The shared compiler lowers per-attack tables to Csound-owned temporary storage so that even legacy global-looking handles cannot alias between notes. Keep standalone generation unchanged.

At cold audition, main prepares the isolated selection once and supplies its fixed requirements to the empty host. The pending attempt owns its reader leases through adoption or cancellation. Main validates known GEN01 offsets before opening the device, then rechecks the project fence. The engine checks final opcode and operand identities in the private voice compiler. No IPC change or new device owner is needed.

The extension uses original MIT code in data and native, original GPL app code and documentation in its existing scope. The desktop project and sample remain local test inputs. No fixture material, Csound source, Java implementation, new dependencies or bundled media enter the distribution.

### Playback lifecycle at review handoff

| Owner and phase | Competing event | Transition |
| --- | --- | --- |
| Project Audio prepares a cold audition host | Cancellation or a newer audition arrives | Recheck the attempt and generation before opening the device. Prepare the latest selection, build the full Score host for a joined project request, or return to idle. Retire any partially opened host before retrying. |
| Native engine has staged an audition | An audition, Play or Stop supersedes it | Main fences delivery, requests cancellation and waits for the in-flight decision before reading the next run. If adoption already won, only a matching sender and request may stop that preview with its run fence. |
| A preview owns the transport | Audio Off, output replacement or project switch | The graph fence immediately hides the preview. Retirement receipts or confirmed close release its media. |
| A Machine definition is awaiting admission | The document advances before a receipt | The confirmed publication updates the audio overlay for the captured source. The current edit remains pending when its source differs. An unadmitted insertion stays editable after a failed publication. |
| An audition has parked the Score | Play returns to the Score | Publish the Score and any changed loop range together. Surface preparation errors before returning transport ownership. |
