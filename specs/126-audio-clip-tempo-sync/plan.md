# Implementation Plan — AudioClip import and tempo sync

**Branch** `codex/clip-launcher` · **Spec** 126 · **Release** 3.1.0 · **Date** 2026-12-04 · [Feature specification](spec.md)

## Summary

Ship a usable timeline-only increment first. An existing Score AudioClip gains a waveform-based Fit to Beats command, a uniform pitch-preserving clock and portable Score rendering with zero launcher scenes. Direct bin import can then use the existing media service and history, and Clips can perform and place the same recording with correct phase. One AudioClip owns the source calibration. Score exports describe original media in stock Csound. Clips reads a privately prepared dry excerpt through its existing Track reader.

## Technical Context

| Area | Design |
| --- | --- |
| Platform | Existing TypeScript, browser-safe `@blue/data`, Electron main/preload and React 19 workbench. Use workspace pnpm/Vite+, Chromium browser tests and the stock double-precision Csound 7 runtime. Target macOS, Linux and Windows under the existing engine profiles. |
| Persistence and media | Add one optional locally versioned AudioClip XML element. Source media uses the existing reference/managed-copy and Save As rules. Main owns the document, history, verified media observations and transient preparation files. No new bundled dependency. |
| Playback | Bounded GEN01 + shared-cursor `mincer` recipe with explicit warm-up and seam qualification. Score emits original-media CSD. For Clips, a private one-shot `csound-performance-v1` job renders dry float PCM before the normal reader is scheduled. Fixed positive effective tempo per audible Score interval and existing fixed whole-project Clips profile. |
| Components and cost | Fit arithmetic is constant per clip. Static content loads only the selected excerpt per distinct table. Live preparation cost scales with distinct requested excerpts/output frames. Deduplicate and lease completed files. Compare clips with differing source and output rates, simultaneous Tracks and far offsets. |
| Validation | Portable XML and arithmetic tests, main/history/ingress tests, browser tests in both hosts, stock audio renders including independent export, and local listening. Musical-boundary, channel, seam and pitch bounds are measured on audio samples. Existing opt-in tools own scheduling/CPU wall-time measurements. |

## Constitution Check

| Gate | Before research | After design |
| --- | --- | --- |
| I. Portable data core | Pass. Data and generation stay portable. Hosts perform I/O. | Pass. Data receives observations, derives a single mapping and emits CSD via static imports. Main owns files and jobs. Renderers submit typed intents. Public units, diagnostics and copies require TSDoc and `docs:api`. |
| II. Java behavior and XML | Pass. Native playback and AudioClip history are the baseline. | Pass. The [compatibility contract](contracts/project-xml.md) pins historical aliases, default native behavior, strict optional fields, conflicting values and one-way compatibility. Java AudioFile, libraries and Blue Live preserve their established behavior. Native left-trim unit correction is intentional. |
| Migration order and standalone roots | Pass. The feature adds class-local timing. | Pass. Legacy Audio Layer migration precedes Track deserialization. Track, bin and clipboard use the same AudioClip reader/copier. Disk/library/BlueShare Instrument and Effect roots have no AudioClip extension. |
| III. Canonical state and history | Pass. Main’s BlueData and ProjectHistory own all durable edits. | Pass. Both authoring owners share atomic model intents. Import, replacement, Fit, trim, mode, copy and placement have commit/undo/redo coverage, including dirty state, stable identities and runtime adoption. Preview and cache state are transient. |
| IV. Runtime and transport isolation | Pass. Use the existing external engine boundary. | Pass. A private, cancellable one-shot worker uses the selected external Csound library independently of live/disk jobs. Clips uses existing typed numeric file-reader events. Score can play in standard mode without enabling shared transport takeover. |
| Host paths | Pass. Media identity, native paths and Csound text are different boundaries. | Pass. Reuse host observations, anchor relocation, safe path quoting and validated filename-byte encoding. Test Windows native paths/ACL errors, Unicode, quotes and Save As. Private paths cannot enter portable documents. |
| V. Regression safety | Pass. Capture native and Java evidence before altering trims or generation. | Pass. [Quickstart](quickstart.md) pairs old/new XML, first-class zero-scene editing, cross-surface audio and scheduling with atomic failure and fixed-fixture measurements. Real-engine audio qualification remains implementation work. |
| Correctness and performance | Pass. Deterministic sample and operation counts run in ordinary CI. | Pass. Data arithmetic, repeated wraps and pitch/seam comparisons stay in normal tests. No new wall-clock performance target. Use [performance procedures](../../docs/performance-testing.md) on controlled equipment for optional speed data. |
| VI. License and provenance | Pass. Use original Blue code and public stock opcodes. | Pass. App and docs remain GPL-3.0-or-later. Blue data and native engine code are in their existing MIT scopes with existing package notices. Source references are observational. No Java GPL source translation into data/core, bundled Csound, third-party DSP code or external sample assets. No changed distribution obligations. [Licensing](../../LICENSING.md) · [Native notices](../../native/blue-engine/THIRD_PARTY_NOTICES.md) |

## Project Structure

### Documentation

[Research and measurements](research.md) · [Data model](data-model.md) · [Project XML](contracts/project-xml.md) · [Editor and import](contracts/authoring.md) · [Playback](contracts/playback.md) · [Quickstart](quickstart.md) · [Tasks](tasks.md)

### Source code

| Owning area | Changes |
| --- | --- |
| `packages/blue-data/src/score/audio/`, `src/score/track/`, `src/blue-data/csd-policy.ts`, `src/utilities/csd-render.ts` | Extend AudioClip, strict XML, copy/trim/fit, interval tempo interpretation and original-media CSD. Add one shared stretch recipe and preserve existing routing paths. |
| `packages/blue-data/src/clips/` | Carry tempo and bounds through copied objects and partial placement. Reuse selected-bin preparation and the existing numeric reader contract for derived audio. |
| `packages/blue-app/src/shared/project-editor/`, `src/main/project-history-*`, `src/renderer/components/workbench/panels/score-object/` and `panels/score/` | Typed owner-aware edits, snapshots, history routing, direct timeline command, waveform and canvas gesture/keyboard semantics. |
| `packages/blue-app/src/main/file-manager-service.ts`, `score-object-file-operations.ts`, `audio-file-access.ts`, `clip-media-paths.ts`, preload and `ClipsPanel.tsx` | Verified OS/File Manager/picker ingress, owner-aware access, shared managed-file adoption and stale request protection. |
| `packages/blue-app/src/main/audio-layout-preflight.ts`, `csd-generation.ts`, `csd-export.ts`, `render-to-disk.ts`, `clip-playback.ts`, `engine-runtime.ts` | Manifest scope, portable exports, isolated preparation, stale jobs, file leases and publication at existing boundaries. |
| `native/blue-engine/tests/cpp/`, package tests, `docs/manual/` | Real stock-engine audio correctness, renderer and history coverage, cross-platform evidence and musician-facing instructions. |

## Delivery and acceptance gates

1. Pin the source clock and legacy serialization/trim fixtures and seed the original audio qualification inputs. Validate both the chosen bounded stereo reader and the known cold-loop failure before exposing the new mode.
2. Deliver Score-only Fit, trim, waveform and persistence through the normal editor and Track canvas. Compare standard Score, disk and standalone CSD at multiple project tempos. Direct bin import can proceed independently once the underlying model and file ownership are available.
3. Admit only fully prepared launcher media. Reuse its stable Track reader, re-evaluate at loop wraps, and preserve both full and partial placements at the same rate. Keep ordinary Score rendering isolated from unused bins.
4. Complete the end-to-end audio, stale-state, legacy XML and cross-platform checks in the quickstart. The seam and attack checks are release gates for the stretch mode. An unresolved audio failure keeps the associated task open.

## Complexity Tracking

The two playback paths have one DSP recipe. Standalone export must reopen from original media with Blue closed. Live launching also needs prepared file lifetimes and bounded work at the quantized boundary. The existing one-shot performance worker and native file reader provide both properties without changing the engine protocol. All constitution gates pass for this design.
