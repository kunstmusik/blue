# Implementation plan — Clips panel and scene authoring

**Branch** `codex/clip-launcher` · **Date** 2026-12-03 · **Release** 3.0.0 · [Spec 125](spec.md)

## Summary

Clips uses the existing Score Tracks for columns and optional project-owned scenes for rows. A composer can create and edit SoundObjects directly, copy Track or Blue Live material, launch clips and scenes, or preview an editable Score arrangement. The per-clip Loop/One-shot mode applies to launcher playback and finite placement. Live playback extends the Blue-owned Runtime Score scheduler on stock Csound. Spec 124 continues to own ordinary Score reconciliation.

## Technical context

| Area | Decision |
| --- | --- |
| Platform | Existing TypeScript `@blue/data`, Electron main/preload and React workbench. Windows x64, Linux x64 and macOS arm64. No new package or external service. |
| Persistence | One optional version-1 `clips` project section. The Score and Blue Live retain their own canonical models. Main owns the active BlueData and ProjectHistory. Docking follows workbench settings. Selection, preview and pointer state are ephemeral. |
| Scale | Store only occupied or Stop cells. Derive other grid cells. Work per placement depends on actual repeats and affected Tracks. Verify many sparse columns/rows and deterministic counts in ordinary CI. No new elapsed-time release budget. |
| Tests | Workspace-local Vite+ and Vitest, Chromium browser correctness, TypeScript host tests and app builds. Existing Java fixtures are parity evidence. Test audio and XML inputs can be synthetic. |
| Version and isolation | Same branch as Spec 124. Negotiate the optional `runtime-score-clips-v5` capability for launching. Authoring stays available on every supported host, including with an older or missing engine. |

## Constitution check

| Gate | Before research | After design / evidence to retain |
| --- | --- | --- |
| I. Portable data core | PASS. Put scene ownership, copy, placement arithmetic and validation in host-neutral data code. | PASS. Use static imports, native model operations and the shared XML reader. Filesystem and renderer activities stay in hosts. Public signatures need TSDoc and API-doc validation. |
| II. Java compatibility and XML | PASS. Existing legacy readers/writers, Set membership and Track admission are the baseline. | PASS. Optional locally versioned section, shared reference map, stored order, strict shapes and atomic diagnostics. Blue 3.0 and Java forward-read limits are documented. Existing no-scene fixture output and standalone resources have regression coverage. |
| Migration scope and ordering | PASS. New project-level data has no historical aliases requiring conversion. | PASS. Existing raw migrations run first. Resolve this extension after Score/library load. Reuse class-local SoundObject/AudioClip rules reached by disk, library and BlueShare. Reject unknown or dangling contents before activation. |
| III. Ownership, IPC and history | PASS. BlueData, main and window each own a distinct lifetime. | PASS. Validate versioned addresses and typed patches. Cover each writer, Track/library cascades, exact savepoints, row/clip/Score identities, retries and compound undo/redo. No exemption. |
| IV. Runtime isolation | PASS. Offline authoring requires no Java, Csound, device or running transport. | PASS. Distinguish dormant assets from render roots. Carry Clips-only classification through compaction and engine startup. Actual Score placements use the existing Spec 124 path. |
| IV. Quantized launch | PASS. Main owns the selected document, session-local Track keys, device and engine session. Each accepted launch captures the project’s independent play-position mode. The audio thread resolves the entry phase at the switch, including partial loops and file-reader offsets. | PASS. Native adopts the requested clip set on the performance thread. Scope voices by launch instance and retain a carried clip's origin. The renderer receives engine-confirmed playing and queued IDs. Native computes the next musical boundary from the performance frame and the project grid. Normal realtime mixer taps and bindings drive clip meters. Test native timing and release, stale publication, terminal callbacks, and compatibility with the existing Score and Blue Live paths. |
| V. Verification and performance | PASS. Retain deterministic behavior in ordinary CI and verify the user-visible workbench. | PASS. Unit, project/history, browser and cross-platform tests are mapped in the quickstart. Cover lossless copy, partial-tail admission, stale commits, detached focus and idle/running isolation. No elapsed-time proxy or speed acceptance claim. |
| VI. License and provenance | PASS. Original code within existing scopes. | PASS. MIT Blue data code with the existing MIT AND Apache-2.0 distribution, GPL-3.0-or-later app, GFDL 1.3 manual. Java/vendor manuals are behavioral references. Existing fixture is read in place. No copied vendor code, new dependency, bundled sample or notice change is planned. |

[Constitution](https://github.com/kunstmusik/blue/blob/d2a584660bd9a3ea29c8c7c378de57ed55527d1c/.specify/memory/constitution.md) · [Licensing](../../LICENSING.md) · [Lifecycle review](../../docs/modularization.md#lifecycle-and-gesture-review) · [Research decisions and revisions](research.md)

## Project structure

| Existing integration point | Planned work |
| --- | --- |
| `packages/blue-data/src/clips/` (new), `src/blue-data.ts`, `src/blue-data/xml-policy.ts`, `src/index.ts` | Scene model, XML codec, pure preflight/placement, public documentation, copy/remap hooks. Reuse `score/track`, `score/audio`, registry and TimeContext. |
| `packages/blue-app/src/shared/project-editor/`, `src/shared/project-history.ts` | Add scene projection and tagged intents. Resolve existing Track references, clip/LiveObject IDs and exact revision in the canonical owner. |
| `packages/blue-app/src/main/project-history*.ts`, `src/main/ipc/project-document-ipc.ts`, `src/preload/preload.ts` | Add Clips to the history graph, snapshot and commit routing. Add a read-only preview to the existing typed boundary. Apply Score insertion in one prepared transaction. |
| `packages/blue-app/src/main/unified-library/project-adapter.ts`, `src/main/audio-file-access.ts`, `src/main/project-runtime-reconciliation.ts`, `src/main/main.ts` | Library-use accounting, media ownership and the split between authored data and execution. Audit save/replacement, history replay and pending startup against the new owner. |
| `packages/blue-app/src/main/clip-playback.ts`, `src/main/engine-bridge.ts`, `packages/blue-engine-client`, `native/blue-engine` | Resolve scene intent in the canonical document, publish one complete source set, adopt it in Blue's performance thread and project the applied instance IDs back to the grid. |
| `packages/blue-app/src/shared/workbench-menu.ts`, `src/renderer/components/workbench/`, `src/renderer/stores/` | Register a peer editor, typed snapshot consumption, Track-named bins with separate control and object targets, keyboard actions, source menus and preview. Direct creation uses the existing SoundObject registry. Open the existing type-specific editor on a stable clip reference. The hosting window owns menus and competing gestures. |
| `docs/manual/`, `specs/125-clips-scene-authoring/` | User instructions and compatibility note in the manual. Supporting design and acceptance below. |

## Implementation sequence

1. **Persist and address scenes.** Build the small scene aggregate, strict project extension and history root first. Use existing project load fixtures and a synthetic two-group fixture with identical Track display names. Exercise ID-preserving history and independently generated duplicate IDs.
2. **Ship the minimum usable panel.** Register Clips, expose its no-Track action, show root Score order, and support scene/Stop operations, including Track/group removal and undo. Make sure old layouts can open it from the menu and a detached window acts on the correct document.
3. **Populate scenes.** Introduce conditional source admission while copying, per-clip mode and metadata, deliberate library links, resource access and single-step undoable replacement. Add the two source menu actions using serializable identity and existing history. Test independent deep copies and Blue Live's multi-object Set.
4. **Materialize to Score.** Build the canonical preflight shared by preview and commit. Use the half-open timing and crop rules in the contract. Validate before cloning/publishing. Reconcile actual Score edits once per history transition. Add keyboard-operable previews in both window hosts.
5. **Qualify the release surface.** Run compatibility, CLI render isolation, library and project replacement tests, desktop/browser builds, Linux/Windows CI and manual verification. Keep the draft independent of the 3.0 release.
6. **Author directly in the grid.** Support one-click Stop/clear, double-click PianoRoll creation and a right-click chooser. Use one history entry per edit and keep selection and opening an editor transient. Exercise the same changes in the main workbench and a detached Clips panel, including cancelled or superseded clicks and editing the resulting SoundObject.
7. **Launch through Runtime Score.** Prepare selected clips through Track-aware generation in a detached project. Main submits one complete revision for each clip or scene action, retaining the instance IDs of carried Tracks. Native validates and adopts it on a block boundary, runs each cycle against the shared clock, releases scoped voices and reports the playing instances. Both views display that feedback. Verify numeric notes and file-backed audio with the stock library. The native and client changes are original MIT code in their existing scopes. Use the normal asynchronous project orchestra compiler once per performance and route numeric events to its compiled instrument numbers. Bind each Csound instance at initialization so two clips or a clip and ordinary input can share a target. Verify BlueSynthBuilder controls and filters, generated instruments, scoped release and real compiler diagnostics.
8. **Edit a playing loop and exchange SoundObjects.** Main prepares committed edits through the active orchestra. Blue Engine owns the wrap and cycle lifetime. The Score and Clips renderers share the SoundObject clipboard, and main deserializes copies through the existing project history boundary. Test note edits against Csound and exercise both popup transfer directions.

## Design artifacts

- [Research](research.md) records why the model, earlier-reader behavior, partial copying and runtime boundary fit Blue.
- [Data model](data-model.md) defines identities, ownership and lifecycle.
- [Project XML contract](contracts/project-xml.md) defines shapes, load ordering and diagnostic recovery.
- [Authoring and placement contract](contracts/authoring-and-placement.md) defines commands, concurrency and musical examples.
- [Quickstart](quickstart.md) defines acceptance on a working implementation.

The initial partial-copy rule covers zero-fade file-backed audio. All admitted authored SoundObjects can be placed over whole extents. The launcher validates its narrower runtime content and device requirements when requested.
