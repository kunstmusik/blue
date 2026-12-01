# Implementation Plan: Machine Consolidation

**Branch**: `codex/machine-consolidation` | **Date**: 2026-11-04 | **Spec**: [spec.md](spec.md)

**Input**: `specs/119-machine-consolidation/spec.md`

## Summary

Introduce one canonical Machine SoundObject and editor with an explicit Audio / Score / Both output selector, independent of the retained note-text/script source selection. Audio preserves Sound's automatic one-note playback; Score preserves ObjectBuilder's external/Track-targeted generation; Both lets one generator address the private instrument, other instruments, or both, without an extra automatic note. Keep one authored BSB template for controls, presets, local parameters and retained instrument content. Store one outputMode enum, deriving active-path capabilities from it rather than storing redundant enablement flags. Existing Sound and ObjectBuilder readers convert at the shared resource loading boundary after validating their historical contracts.

Extend the existing deferred Sound resource lifecycle to group several self-directed notes under one Machine occurrence. Resolve private instruments after container, Instance, range and processor transformations. Explicit target intent preserves ordinary Track assignment. Existing fixes for UDO collection, tables, helper runtimes, file seeks and per-occurrence envelopes are baseline requirements.

## Technical Context

**Language/Version**: Strict TypeScript targeting ES2022, existing React/Electron toolchain, Csound orchestra/score text, existing Java 17+ helper contract.

**Primary Dependencies**: Existing `@blue/data`, BSB widget/preset/parameter modules, XML `Element` and load contexts, `ProjectHistory`, typed project-editor bridge, existing JavaScript/Jython/Clojure/external execution adapters. No additional dependencies.

**Storage**: Canonical `.blue` XML and accepted resource XML in existing library storage. Existing library metadata remains a projection. Renderer editor state and generated resource bindings are transient.

**Testing**: Vitest data and app correctness suites, XML/resource acceptance and copy tests, project-history round trips, renderer/editor tests, built CLI integration and Csound execution. Native Windows coverage for host-path scenarios. Opt-in performance commands remain separate.

**Target Platform**: Supported macOS, Windows and Linux desktop builds and Node CLI. Data production source remains browser-safe and host-neutral.

**Project Type**: Desktop authoring and portable composition/compiler library with headless compilation.

**Performance Goals**: Retain existing application budgets. One generator execution per source request, one private instrument per surviving occurrence, and one shared parameter set for all self notes in that occurrence. No timing-based correctness assertions.

**Constraints**: Accepted historical data survives conversion/copy/save; explicit self targeting; no per-note private instrument proliferation within hybrids; no runtime state in XML; no canonical mutations during render; history for every durable edit; no cross-license source translation.

**Scale/Scope**: Two legacy SoundObject families, three output choices, two custom score-source kinds and four existing script languages. All normal project/resource import, editor, preview, freeze, library, clipboard, desktop and CLI render paths are included. Private-instrument Live Space triggering and script curve sampling are bounded out in the spec.

## Constitution Check

The first column records the proposed design gate before research. The final column records the check after the research and contracts were completed. These are design compliance checks, not implementation acceptance results.

| Gate                                 | Before research                                                   | After design                                                                                                                                                                                                               |
| ------------------------------------ | ----------------------------------------------------------------- | -------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| Portable data core                   | PASS. Model, XML and musical transformations stay in data.        | PASS. Static imports and existing abstract runtime clients only. Hosts retain filesystem, process and transport work.                                                                                                      |
| Java and project compatibility       | PASS. Read legacy shapes and preserve corrected current playback. | PASS. Java revision and historical writer changes are recorded in research.md. Canonical Machine is a TypeScript extension. The approved envelope correction remains in effect without a compatibility flag.               |
| Migration scope and ordering         | PASS. Local conversion after concrete legacy validation.          | PASS. Shared dispatch owns conversion before reference publication. Existing project graph migrators run first. Canonical reload is stable and independent roots require no project version.                               |
| Canonical ownership and contracts    | PASS. One BSB template per Machine.                               | PASS. No duplicated controls or presets. Distinct BSB metadata and locks survive. XML, rendering and editor contracts name owners and failures.                                                                            |
| Project history and undo/redo        | PASS. Existing bridge owns project edits.                         | PASS. Explicit labels and restoration matrix cover modes, content, instrument activation, curves, presets, shared references and running-audio reconciliation. No non-undoable edit exception.                             |
| Runtime and engine isolation         | PASS. Reuse installed host clients.                               | PASS. Active generator and processors determine runtime use. Inactive script language alone does not require Java. Native engine protocol changes are unnecessary.                                                         |
| Host-path portability                | PASS. Native paths retained.                                      | PASS. Existing external/Java/file-audio preparation is reused. Embedded Csound paths change only at existing boundaries. Validation includes Windows fixtures and native Windows runs when implementing.                   |
| Verification evidence                | PASS. Focused legacy, hybrid and history scenarios planned.       | PASS. Quickstart and contracts identify required ordinary correctness tests and end-to-end Csound/CLI checks. Local Java-generated artifacts are supplemental, with self-contained fixtures required in CI.                |
| Correctness/performance separation   | PASS. Count-based invariants in ordinary tests.                   | PASS. No new speed acceptance budget or hosted gate. Existing opt-in performance workflow stays authoritative.                                                                                                             |
| License compatibility and provenance | PASS. Original changes within existing scopes.                    | PASS. MIT data/CLI, GPL-3.0 app and existing EPL Java process remain separated. Java GPL source is evidence only. Existing examples retain their notices. No new third-party material, assets or dependencies are planned. |

A discovered BSB copy/synchronization loss risk is an implementation prerequisite in the first slice. Accepted parameters must remain authoritative through conversion, snapshot and copy. Activation of the new readers is blocked until the focused preservation tests pass.

## Project Structure

### Documentation (this feature)

```text
specs/119-machine-consolidation/
├── spec.md
├── checklists/requirements.md
├── plan.md
├── research.md
├── data-model.md
├── quickstart.md
└── contracts/
    ├── machine-xml.md
    ├── generation.md
    └── editor-and-history.md
```

### Source Code (repository root)

```text
packages/blue-data/src/
├── sound-objects/
│   ├── machine.ts                        # canonical authored model and generation facade
│   ├── machine-xml.ts                    # validated canonical and legacy conversion
│   ├── sound.ts                          # deprecated source-compatible adapter
│   ├── object-builder.ts                 # deprecated source-compatible adapter
│   ├── sound-object-registry.ts          # finite accepted types and placement descriptors
│   ├── register-sound-object-types.ts
│   ├── sound-occurrences.ts              # extend existing finalization responsibility
│   └── note.ts                           # target and occurrence provenance
├── instruments/blue-synth-builder.ts     # preserve authoritative accepted parameters
├── utilities/score.ts                    # group placement and repetition
├── blue-data/{csd-policy,runtime-policy}.ts
└── libraries/                           # existing resource ingress/transfer facades
packages/blue-app/src/
├── shared/project-editor/               # typed snapshots, patches and identity mapping
├── shared/{unified-library,library-resource-source}.ts
├── main/                                # preview, library, freeze and runtime validation
└── renderer/components/workbench/panels/score-object/
    ├── editor-registry.tsx
    └── editors/MachineEditor.tsx
packages/blue-cli/src/                    # host preparation and built-binary acceptance
specs/039-sound-score-object-editor/      # retained record of the approved Java divergence
```

**Structure Decision**: Add one canonical model and a local XML adapter. Keep the existing occurrence finalizer as the compilation seam. Reuse BSB widgets, code editors, automation UI and project history. Retain the two exported legacy constructor adapters to preserve real library callers, with distinct historical defaults and inherited Machine serialization. Production dispatch uses Machine capabilities and active state rather than legacy constructor names.

## Phase 0 — Research decisions

Research is complete in [research.md](research.md). Its decisions resolve explicit output selection versus score-source configuration, template ownership, legacy loading and identities, per-note self/ordinary targeting, hybrid occurrence grouping, runtime/Live eligibility, resource lifetimes, editor/history integration and verification.

## Phase 1 — Design

The authored state and transient entities are defined in [data-model.md](data-model.md). The contracts define the accepted XML grammar, target/occurrence transformations and editor mutation surface. The [quickstart](quickstart.md) is the implementation validation guide.

### Implementation slices for later task generation

1. **Data acceptance and preservation** — Add the canonical model, explicit outputMode and independent score-source settings with schema tests. Map Sound to AUDIO and ObjectBuilder to SCORE/SCRIPT. Retain all accepted BSB parameters during synchronization and history copies. Preserve legacy names, comments, flags, whitespace and identities. Only then enable alias conversion before reference-map publication.
2. **Generation and occurrence grouping** — Select the Audio automatic-note or Score/Both custom-generation path from outputMode. Extract the proven ObjectBuilder execution pipeline into Machine generation; skip it in AUDIO and emit no private resources in SCORE. Parse explicit self targets before numeric binding, allowing self-only, ordinary-only and mixed output in BOTH without an extra automatic note. Extend the existing occurrence provenance and group-aware container transforms. Replace Sound class-name detection with an active-private-resource predicate so score-only legacy behavior retains its existing range path. Preserve single-note behavior and note processor target changes. Keep deferred resource finalization after the outermost score processor.
3. **Host and resource integration** — Update runtime detection, registry metadata, resource classification, library projections, clipboard, preview and freeze. Make Live eligibility inspect active Machine state and shared references on insertion and mutation. Keep desktop and CLI host preparation convergent.
4. **Editor and history** — Introduce typed Machine payload/patch variants carrying outputMode independently of score-source mode. Expose Audio / Score / Both and explain embedded self versus ordinary note targets. Reuse BSB/interface, instrument code, score code and curve views in one editor. Show only mode-relevant tabs, fall back to Interface when the selected tab becomes hidden, and retain all hidden content. Place the shared Edit code setting in Score/Instrument/UDO toolbars. Put contextual target guidance behind a Score-source info icon using existing dialog focus, host-document portaling and event isolation. Update creation menus and conversion actions. Reuse compact graph-delta history and owner-only BSB preparation for Machine interface/preset edits, with bounded-byte and clone-count regressions. Preserve authored disabled content and history identities; reject incompatible Live output changes atomically.
5. **Acceptance and retirement** — Run the full legacy-to-Machine-to-save/reopen/render matrix, all output choices and transitions, self-only/ordinary-only/mixed hybrids, grouping/range tests, host failures, project history and renderer workflows. Assert no inactive-path execution or unintended extra note. Remove duplicate production editor paths and legacy type dispatch after the replacement paths have coverage. Keep public adapters and input aliases.

No implementation task list is generated during this planning command.

### Module review and rollback

| Responsibility            | Interface and dependencies                                                               | Test seam                                            | Rollback unit                                                                                 |
| ------------------------- | ---------------------------------------------------------------------------------------- | ---------------------------------------------------- | --------------------------------------------------------------------------------------------- |
| Machine authored state    | SoundObject facade and existing BSB template; data only                                  | Model/copy/round-trip tests                          | Model and new schema readers before activation                                                |
| Legacy conversion         | Shared XML dispatch calls validated legacy readers once; never UI or host code           | Standalone and project/reference-map acceptance      | Alias registrations and conversion mapping                                                    |
| Grouped private resources | Existing occurrence finalizer consumes explicit bindings after pure note transformations | Generator, Instance, range and processor tests       | Provenance and transforms together; restoring per-note allocation alone is unsafe for hybrids |
| Shared editor             | Typed bridge snapshot/patch; existing views consume serializable projections             | Reducer, history, renderer and preview tests         | Machine editor and its bridge contract                                                        |
| Legacy public adapters    | Existing exported names delegate to Machine and retain constructor defaults              | External-caller construction and serialization tests | Thin adapters stay until a separately approved public-interface change                        |

These are demonstrated seams with multiple existing callers. No generic generator plugin framework, new runtime manager, new storage backend or new native engine protocol is introduced.

## Complexity Tracking

No constitutional violations require an exception. The legacy constructor adapters are retained because both exported constructors have existing callers and different defaults. The separate transient occurrence identity is required because multiple notes in one hybrid share resources, while repetitions must isolate them.

## Workflow execution record

- The registered mandatory Git feature hook could not run because its extension script is absent. A direct `git worktree add` created `codex/machine-consolidation` under the required `.worktrees` root. The available core create-new-feature script then created exactly one feature, number 119.
- The core setup-plan script resolved the correct feature directory. Its returned `BRANCH` value is the feature-state name `119-machine-consolidation`; the verified Git branch is `codex/machine-consolidation`.
- The configured after-specify, before-plan and after-plan commit hooks are optional. They are offered in chat and skipped. Extension configuration and the original checkout are not modified.
